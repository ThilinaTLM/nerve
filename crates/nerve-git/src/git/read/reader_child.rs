//! The isolated reader itself: the server binary runs [`run_reader_child`] under a
//! hidden subcommand.

use std::fs;

use tokio::io::AsyncWriteExt;

use super::protocol::{
    Frame, INPUT_BYTES, Identity, Input, WireFile, WireSnapshot, checked_snapshot,
};
use crate::cancellation::CancelFlag;
use crate::git::project::{Repository, discover};
use crate::git::{ErrorKind, GitReadError, SnapshotOptions, read_snapshot};

fn failure(kind: ErrorKind) -> GitReadError {
    GitReadError::new(kind, "Isolated Git read failed.")
}

/// The checkout being read is the project root entry: discovery also lists other
/// worktrees inside the directory.
fn root_repository(work_dir: &str, cancel: &CancelFlag) -> Result<Repository, GitReadError> {
    let discovery = discover(work_dir, cancel)?;
    discovery
        .repositories
        .into_iter()
        .find(|repository| repository.relative_path == ".")
        .filter(|_| discovery.project_is_repo)
        .ok_or_else(|| failure(ErrorKind::NotRepository))
}

/// The expected identity is checked before any detailed read can run a filter.
fn read(input: &str) -> Result<Frame, GitReadError> {
    if input.len() > INPUT_BYTES {
        return Err(failure(ErrorKind::LimitExceeded));
    }
    let input: Input = serde_json::from_str(input).map_err(|_| failure(ErrorKind::Internal))?;
    let cancel = CancelFlag::default();
    let path = input.expected.work_dir.clone();
    let identity = Identity::of(&root_repository(&path, &cancel)?);
    if !identity.same(&input.expected) {
        return Err(failure(ErrorKind::InvalidInput));
    }
    let detailed = read_snapshot(
        &path,
        SnapshotOptions {
            include_ignored: input.include_ignored,
            status_limit: 20_000,
            recent_commit_limit: 0,
            stash_limit: 0,
            ..SnapshotOptions::default()
        },
        &cancel,
    )?;
    let after = root_repository(&path, &cancel)?;
    let canonical = |path: &str| {
        fs::canonicalize(path)
            .ok()
            .and_then(|path| path.to_str().map(str::to_string))
            .ok_or_else(|| failure(ErrorKind::InvalidInput))
    };
    let (Some(work_dir), true) = (
        &detailed.work_dir,
        Identity::of(&after).same(&input.expected),
    ) else {
        return Err(failure(ErrorKind::InvalidInput));
    };
    let observed = Identity {
        work_dir: canonical(work_dir)?,
        git_dir: canonical(&detailed.git_dir)?,
        common_dir: after.common_dir,
    };
    if !observed.same(&input.expected) {
        return Err(failure(ErrorKind::InvalidInput));
    }
    let snapshot = WireSnapshot {
        head_oid: detailed.head_oid,
        branch: detailed.head_branch,
        detached: detailed.detached,
        upstream: detailed.upstream,
        ahead: detailed.ahead,
        behind: detailed.behind,
        in_progress: detailed.in_progress,
        files: detailed
            .files
            .into_iter()
            .map(|file| WireFile {
                path: file.path,
                renamed_from: file.renamed_from,
                index: file.index,
                worktree: file.worktree,
                untracked: file.untracked,
                ignored: file.ignored,
            })
            .collect(),
    };
    Ok(Frame {
        version: 1,
        ok: true,
        identity: Some(identity),
        snapshot: Some(snapshot),
        error: None,
    })
}

fn frame(input: &str) -> String {
    let result = read(input).and_then(|mut frame| {
        // Fail here, not in the parent, when the snapshot is out of bounds.
        if let Some(snapshot) = frame.snapshot.take() {
            let checked = serde_json::to_value(&snapshot)
                .and_then(serde_json::from_value)
                .map_err(|_| failure(ErrorKind::Internal))?;
            checked_snapshot(checked).map_err(|error| failure(error.category))?;
            frame.snapshot = Some(snapshot);
        }
        Ok(frame)
    });
    result
        .unwrap_or_else(|error| Frame::failure(error.kind))
        .serialize()
}

/// Writes one frame to stdout and then waits to be killed: the parent must stop
/// the whole group, so that a filter that ignores SIGTERM is not orphaned after
/// its leader exits.
pub async fn run_reader_child(input: String) {
    // A handler, not SIG_IGN: the filters must keep the default.
    #[cfg(unix)]
    let _terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
    let line = tokio::task::spawn_blocking(move || frame(&input))
        .await
        .unwrap_or_else(|_| Frame::failure(ErrorKind::Internal).serialize());
    let mut stdout = tokio::io::stdout();
    if stdout.write_all(line.as_bytes()).await.is_ok() && stdout.flush().await.is_ok() {
        std::future::pending::<()>().await;
    }
}
