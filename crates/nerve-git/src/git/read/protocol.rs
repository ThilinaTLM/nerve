//! The frames between the server and its isolated reader. Errors cross as a
//! category only: native messages may hold filter commands or remote URLs.

use std::collections::HashSet;

use nerve_files::path_key::path_key;
use serde::{Deserialize, Serialize};

use crate::git::project::{Counts, ProjectSnapshot, Repository};
use crate::git::{ErrorDetail, ErrorKind, FileStatus};

pub(super) const INPUT_BYTES: usize = 8 * 1024;
pub(super) const OUTPUT_BYTES: usize = 8 * 1024 * 1024;
pub(super) const STDERR_BYTES: usize = 64 * 1024;
const MAX_FILES: usize = 20_000;
const MAX_PATH: usize = 4096;
const CODES: [&str; 9] = [" ", "M", "A", "D", "R", "C", "U", "?", "!"];
const STATES: [&str; 5] = ["merge", "rebase", "cherry_pick", "revert", "bisect"];
const CATEGORIES: [ErrorKind; 10] = [
    ErrorKind::NotRepository,
    ErrorKind::NotFound,
    ErrorKind::Unsupported,
    ErrorKind::IsolationRequired,
    ErrorKind::InvalidInput,
    ErrorKind::Io,
    ErrorKind::Corrupt,
    ErrorKind::LimitExceeded,
    ErrorKind::Internal,
    ErrorKind::Cancelled,
];

pub(super) fn isolated_error(category: ErrorKind, retryable: bool) -> ErrorDetail {
    let message = match category {
        ErrorKind::Cancelled => "Isolated Git read cancelled.",
        ErrorKind::LimitExceeded => "Isolated Git read resource or output limit reached.",
        _ => "Isolated Git read failed.",
    };
    ErrorDetail::new(category, message, retryable)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Identity {
    pub work_dir: String,
    pub git_dir: String,
    pub common_dir: String,
}

impl Identity {
    pub(super) fn of(repository: &Repository) -> Self {
        Self {
            work_dir: repository.work_dir.clone(),
            git_dir: repository.git_dir.clone(),
            common_dir: repository.common_dir.clone(),
        }
    }

    fn keys(&self) -> Option<[String; 3]> {
        let key = |path: &String| {
            (!path.is_empty() && path.len() <= MAX_PATH)
                .then(|| path_key(path).ok())
                .flatten()
        };
        Some([
            key(&self.work_dir)?,
            key(&self.git_dir)?,
            key(&self.common_dir)?,
        ])
    }

    pub(super) fn same(&self, other: &Self) -> bool {
        self.keys().is_some_and(|keys| Some(keys) == other.keys())
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Input {
    pub expected: Identity,
    pub include_ignored: bool,
}

pub(super) fn serialize_input(
    repository: &Repository,
    include_ignored: bool,
) -> Result<String, ErrorDetail> {
    let input = serde_json::to_string(&Input {
        expected: Identity::of(repository),
        include_ignored,
    })
    .map_err(|_| isolated_error(ErrorKind::InvalidInput, false))?;
    if input.len() > INPUT_BYTES {
        return Err(isolated_error(ErrorKind::LimitExceeded, false));
    }
    Ok(input)
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct WireFile {
    pub path: String,
    pub renamed_from: Option<String>,
    pub index: String,
    pub worktree: String,
    pub untracked: bool,
    pub ignored: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct WireSnapshot {
    pub head_oid: Option<String>,
    pub branch: Option<String>,
    pub detached: bool,
    pub upstream: Option<String>,
    pub ahead: Option<u32>,
    pub behind: Option<u32>,
    pub in_progress: Vec<String>,
    pub files: Vec<WireFile>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Frame {
    pub version: u8,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identity: Option<Identity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<WireSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Frame {
    pub(super) fn failure(category: ErrorKind) -> Self {
        Self {
            version: 1,
            ok: false,
            identity: None,
            snapshot: None,
            error: Some(category.as_str().to_string()),
        }
    }

    /// One line, replaced by a limit failure when too large.
    pub(super) fn serialize(&self) -> String {
        let encode = |frame: &Self| serde_json::to_string(frame).map(|line| line + "\n");
        match encode(self) {
            Ok(line) if line.len() <= OUTPUT_BYTES => line,
            _ => encode(&Self::failure(ErrorKind::LimitExceeded)).unwrap_or_default(),
        }
    }
}

fn invalid() -> ErrorDetail {
    isolated_error(ErrorKind::Corrupt, false)
}

fn text(value: &str, maximum: usize) -> Result<(), ErrorDetail> {
    if value.is_empty() || value.contains('\0') || value.len() > maximum {
        return Err(invalid());
    }
    Ok(())
}

fn relative(path: &str) -> Result<(), ErrorDetail> {
    text(path, MAX_PATH)?;
    let drive =
        matches!(path.as_bytes(), [letter, b':', b'/' | b'\\', ..] if letter.is_ascii_alphabetic());
    if path.starts_with('/') || drive || path.split('/').any(|part| part == "..") {
        return Err(invalid());
    }
    Ok(())
}

/// Checks the shape and bounds, and computes the counts from the files.
pub(super) fn checked_snapshot(wire: WireSnapshot) -> Result<ProjectSnapshot, ErrorDetail> {
    if wire.files.len() > MAX_FILES {
        return Err(isolated_error(ErrorKind::LimitExceeded, false));
    }
    let mut states = HashSet::new();
    for state in &wire.in_progress {
        if !STATES.contains(&state.as_str()) || !states.insert(state) {
            return Err(invalid());
        }
    }
    for (value, maximum) in [
        (&wire.head_oid, 128),
        (&wire.branch, MAX_PATH),
        (&wire.upstream, MAX_PATH),
    ] {
        if let Some(value) = value {
            text(value, maximum)?;
        }
    }
    let mut counts = Counts::default();
    let mut seen = HashSet::new();
    let mut bytes = 0;
    let mut files = Vec::with_capacity(wire.files.len());
    for file in wire.files {
        relative(&file.path)?;
        if let Some(renamed) = &file.renamed_from {
            relative(renamed)?;
        }
        if !CODES.contains(&file.index.as_str())
            || !CODES.contains(&file.worktree.as_str())
            || !seen.insert(file.path.clone())
        {
            return Err(invalid());
        }
        bytes += serde_json::to_string(&file).map_err(|_| invalid())?.len();
        if bytes > OUTPUT_BYTES - 64 * 1024 {
            return Err(isolated_error(ErrorKind::LimitExceeded, false));
        }
        if file.ignored {
            counts.ignored += 1;
        } else if file.untracked {
            counts.untracked += 1;
        } else {
            counts.staged += u32::from(file.index != " ");
            counts.unstaged += u32::from(file.worktree != " ");
            counts.conflicted += u32::from(file.index == "U" || file.worktree == "U");
        }
        files.push(FileStatus {
            path: file.path,
            renamed_from: file.renamed_from,
            index: file.index,
            worktree: file.worktree,
            untracked: file.untracked,
            ignored: file.ignored,
        });
    }
    Ok(ProjectSnapshot {
        head_oid: wire.head_oid,
        branch: wire.branch,
        detached: wire.detached,
        upstream: wire.upstream,
        ahead: wire.ahead,
        behind: wire.behind,
        in_progress: wire.in_progress,
        counts,
        files,
    })
}

/// The snapshot of the expected repository, or the reader's failure.
pub(super) fn parse_frame(
    line: &[u8],
    expected: &Identity,
) -> Result<ProjectSnapshot, ErrorDetail> {
    let frame: Frame = serde_json::from_slice(line).map_err(|_| invalid())?;
    if frame.version != 1 {
        return Err(invalid());
    }
    if !frame.ok {
        let category = CATEGORIES
            .into_iter()
            .find(|kind| Some(kind.as_str()) == frame.error.as_deref())
            .unwrap_or(ErrorKind::Internal);
        return Err(isolated_error(category, false));
    }
    match (frame.identity, frame.snapshot) {
        (Some(identity), Some(snapshot)) if identity.same(expected) => checked_snapshot(snapshot),
        _ => Err(invalid()),
    }
}

#[cfg(test)]
#[path = "tests/protocol.rs"]
mod tests;
