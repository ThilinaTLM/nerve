//! Async Git reads: input limits, admission, cancellation and, for repositories
//! with external filters, a killable subprocess that runs the same kernel.

mod isolated;
mod protocol;
mod reader_child;
mod scheduler;

use std::sync::Arc;

use tokio_util::sync::CancellationToken;

pub use isolated::{IsolatedOptions, IsolatedReader, ReaderLaunch};
pub use reader_child::run_reader_child;
pub use scheduler::{QUEUE_FULL, run_isolated_read, run_scheduled};

use super::project::{self, Discovery, Repository, RepositoryResult};
use super::{
    Ancestry, DocumentSource, ErrorDetail, ErrorKind, FileDiff, GitReadError, MetadataOptions,
    MetadataSnapshot, RepositoryInfo, Snapshot, SnapshotOptions,
};
use crate::cancellation::CancelFlag;

const MAX_INPUT_PATH: usize = 4096;

fn detail(category: ErrorKind, message: &str) -> ErrorDetail {
    ErrorDetail::new(category, message, false)
}

fn cancelled() -> ErrorDetail {
    detail(ErrorKind::Cancelled, "Git read cancelled")
}

fn bounded(path: &str, message: &str) -> Result<(), ErrorDetail> {
    if path.is_empty() || path.len() > MAX_INPUT_PATH || path.contains('\0') {
        return Err(detail(ErrorKind::InvalidInput, message));
    }
    Ok(())
}

/// A short read that needs no admission.
async fn blocking<T: Send + 'static>(
    run: impl FnOnce() -> Result<T, GitReadError> + Send + 'static,
) -> Result<T, ErrorDetail> {
    tokio::task::spawn_blocking(run)
        .await
        .map_err(|_| detail(ErrorKind::Internal, "Native Git read failed"))?
        .map_err(project::detail)
}

/// One of the two admitted reads. A cancel waits for the read to stop and never
/// lets superseded data escape.
async fn operation<T: Send + 'static>(
    cancel: &CancellationToken,
    run: impl FnOnce(Arc<CancelFlag>) -> Result<T, GitReadError> + Send + 'static,
) -> Result<T, ErrorDetail> {
    if cancel.is_cancelled() {
        return Err(cancelled());
    }
    let permit = project::admit()?;
    let flag = Arc::new(CancelFlag::default());
    let reading = Arc::clone(&flag);
    let mut work = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        run(reading)
    });
    let result = tokio::select! {
        biased;
        () = cancel.cancelled() => {
            flag.cancel();
            (&mut work).await
        }
        result = &mut work => result,
    };
    if cancel.is_cancelled() {
        return Err(cancelled());
    }
    result
        .map_err(|_| detail(ErrorKind::Internal, "Native Git read failed"))?
        .map_err(project::detail)
}

pub async fn repository_info(path: &str) -> Result<RepositoryInfo, ErrorDetail> {
    let path = path.to_string();
    blocking(move || super::read_repository_info(&path)).await
}

pub async fn snapshot(
    path: &str,
    options: SnapshotOptions,
    cancel: &CancellationToken,
) -> Result<Snapshot, ErrorDetail> {
    bounded(path, "Invalid Git snapshot path")?;
    let path = path.to_string();
    operation(cancel, move |flag| {
        super::read_snapshot(&path, options, &flag)
    })
    .await
}

/// Limits fail explicitly rather than truncate.
pub async fn metadata(
    path: &str,
    options: MetadataOptions,
    cancel: &CancellationToken,
) -> Result<MetadataSnapshot, ErrorDetail> {
    bounded(path, "Invalid Git metadata path")?;
    let path = path.to_string();
    operation(cancel, move |flag| {
        super::repository::read_metadata(&path, options, &flag)
    })
    .await
}

pub async fn discover(root: &str, cancel: &CancellationToken) -> Result<Discovery, ErrorDetail> {
    bounded(root, "Invalid project root")?;
    let root = root.to_string();
    operation(cancel, move |flag| project::discover(&root, &flag)).await
}

pub async fn project_snapshots(
    repositories: Vec<Repository>,
    include_ignored: bool,
    cancel: &CancellationToken,
) -> Result<Vec<RepositoryResult>, ErrorDetail> {
    if repositories.len() > project::MAX_REPOSITORIES {
        return Err(detail(
            ErrorKind::InvalidInput,
            "At most 128 repositories per Git read",
        ));
    }
    for repository in &repositories {
        for path in [
            &repository.relative_path,
            &repository.work_dir,
            &repository.git_dir,
            &repository.common_dir,
        ] {
            bounded(path, "Invalid Git repository descriptor")?;
        }
    }
    operation(cancel, move |flag| {
        project::snapshots(repositories, include_ignored, flag)
    })
    .await
}

pub async fn ancestry(
    path: &str,
    ancestor: &str,
    descendant: &str,
) -> Result<Ancestry, ErrorDetail> {
    let [path, ancestor, descendant] = [path, ancestor, descendant].map(str::to_string);
    blocking(move || super::check_ancestry(&path, &ancestor, &descendant)).await
}

/// Whether the current branch had commits of its own and they are in `base`.
pub async fn is_merged(path: &str, base: &str) -> Result<bool, ErrorDetail> {
    let [path, base] = [path, base].map(str::to_string);
    blocking(move || super::is_merged(&path, &base)).await
}

pub async fn resolve_revision(path: &str, revision: &str) -> Result<String, ErrorDetail> {
    let [path, revision] = [path, revision].map(str::to_string);
    blocking(move || super::resolve_revision(&path, &revision)).await
}

/// Commits reachable from HEAD but from no ref of `remote`.
pub async fn count_unpublished(path: &str, remote: &str) -> Result<u32, ErrorDetail> {
    let [path, remote] = [path, remote].map(str::to_string);
    blocking(move || super::count_unpublished(&path, &remote)).await
}

pub async fn file_diff(
    path: &str,
    original: DocumentSource,
    modified: DocumentSource,
) -> Result<FileDiff, ErrorDetail> {
    let path = path.to_string();
    blocking(move || super::read_file_diff(&path, original, modified)).await
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
