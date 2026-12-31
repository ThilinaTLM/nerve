//! Repository reads in the shapes the git service returns. Every read takes the
//! caller's [`GitCtx`] for its lane, cancellation and deadline.

mod batcher;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use futures::future::join_all;
use nerve_contracts::{GitFileChange, GitRecentCommit, GitStashEntry};
use nerve_git::cli::GitError;
use nerve_git::git::project::{Counts, Discovery, ProjectSnapshot, Repository};
use nerve_git::git::read::{
    IsolatedOptions, IsolatedReader, QUEUE_FULL, ReaderLaunch, run_isolated_read, run_scheduled,
};
use nerve_git::git::{self, read};
use nerve_git::git::{
    DocumentSource, ErrorDetail, ErrorKind, FileDiff, FileStatus, MetadataOptions,
    MetadataSnapshot, Reference, Remote,
};
use nerve_git::lanes::{GitCtx, GitLanes, canonical_git_identity};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use self::batcher::Batcher;
use super::paths::same as same_path;
use super::status::status_code;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BranchState {
    pub head: Option<String>,
    pub detached: bool,
    pub upstream: Option<String>,
    /// Set exactly when there is an upstream.
    pub ahead: Option<u32>,
    pub behind: Option<u32>,
}

/// Branch and working tree only.
#[derive(Clone, Debug)]
pub struct StatusSnapshot {
    pub head_oid: Option<String>,
    pub branch: BranchState,
    pub files: Vec<GitFileChange>,
}

/// Everything but the working tree.
#[derive(Clone, Debug)]
pub struct Metadata {
    pub head_oid: Option<String>,
    pub branch: BranchState,
    pub refs: Vec<Reference>,
    pub remotes: Vec<Remote>,
    pub recent_commits: Vec<GitRecentCommit>,
    pub stashes: Vec<GitStashEntry>,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub metadata: Metadata,
    pub files: Vec<GitFileChange>,
}

#[derive(Debug)]
pub struct RepositoryStatus {
    pub status: StatusSnapshot,
    pub counts: Counts,
    pub in_progress: Vec<String>,
}

/// One repository of a project read; a failure does not fail the others.
#[derive(Debug)]
pub struct ProjectResult {
    pub repository: Repository,
    pub snapshot: Result<RepositoryStatus, ErrorDetail>,
}

#[derive(Debug)]
pub struct ReadObservation {
    pub operation: &'static str,
    pub repo_dir: Option<PathBuf>,
    pub duration: Duration,
    pub succeeded: bool,
}

pub type ReadObserver = Arc<dyn Fn(ReadObservation) + Send + Sync>;

struct Inner {
    lanes: GitLanes,
    isolated: IsolatedReader,
    batcher: Arc<Batcher>,
    shutdown: CancellationToken,
    work: TaskTracker,
    observer: Option<ReadObserver>,
    now: fn() -> SystemTime,
}

#[derive(Clone)]
pub struct GitReads {
    inner: Arc<Inner>,
}

fn fixed(category: ErrorKind, message: &str, retryable: bool) -> ErrorDetail {
    ErrorDetail::new(category, message, retryable)
}

fn io_error(error: std::io::Error) -> ErrorDetail {
    fixed(ErrorKind::Io, &error.to_string(), false)
}

fn lane_error(error: String) -> ErrorDetail {
    GitError::Other(error).into()
}

impl GitReads {
    /// `launch` is the hidden subcommand that runs the isolated reader.
    pub fn new(lanes: GitLanes, launch: ReaderLaunch, observer: Option<ReadObserver>) -> Self {
        Self {
            inner: Arc::new(Inner {
                lanes,
                isolated: IsolatedReader::new(launch),
                batcher: Arc::default(),
                shutdown: CancellationToken::new(),
                work: TaskTracker::new(),
                observer,
                now: SystemTime::now,
            }),
        }
    }

    /// Cancels every read and waits for the running ones.
    pub async fn close(&self) {
        self.inner.shutdown.cancel();
        self.inner.work.close();
        self.inner.isolated.close().await;
        self.inner.work.wait().await;
    }

    /// Runs one read under the caller's and this service's cancellation, never
    /// letting superseded data escape, and reports it.
    async fn owned<T>(
        &self,
        ctx: &GitCtx,
        operation: &'static str,
        repo_dir: Option<&Path>,
        run: impl AsyncFnOnce(GitCtx) -> Result<T, ErrorDetail>,
    ) -> Result<T, ErrorDetail> {
        let started = Instant::now();
        let shutdown = &self.inner.shutdown;
        let cancelled = || fixed(ErrorKind::Cancelled, "Git read cancelled", false);
        let result = if shutdown.is_cancelled() {
            Err(fixed(
                ErrorKind::Internal,
                "Git read backend is closed",
                false,
            ))
        } else if ctx.cancel.is_cancelled() {
            Err(cancelled())
        } else {
            let combined = ctx.cancel.child_token();
            let mut inner = ctx.clone();
            inner.cancel = combined.clone();
            let work = self.inner.work.track_future(run(inner));
            tokio::pin!(work);
            let result = tokio::select! {
                biased;
                () = shutdown.cancelled() => {
                    combined.cancel();
                    work.await
                }
                result = &mut work => result,
            };
            if combined.is_cancelled() {
                Err(cancelled())
            } else {
                result
            }
        };
        if let Some(observer) = &self.inner.observer {
            observer(ReadObservation {
                operation,
                repo_dir: repo_dir.map(Path::to_path_buf),
                duration: started.elapsed(),
                succeeded: result.is_ok(),
            });
        }
        result
    }

    pub async fn discover_project(
        &self,
        ctx: &GitCtx,
        root: &Path,
    ) -> Result<Discovery, ErrorDetail> {
        self.owned(ctx, "project-discovery", Some(root), async |ctx| {
            let root = utf8(root)?;
            run_scheduled(&ctx.cancel, ctx.deadline, |cancel| {
                let root = root.clone();
                async move { read::discover(&root, &cancel).await }
            })
            .await
        })
        .await
    }

    pub async fn project_snapshots(
        &self,
        ctx: &GitCtx,
        repositories: Vec<Repository>,
        include_ignored: bool,
    ) -> Result<Vec<ProjectResult>, ErrorDetail> {
        self.owned(ctx, "project-snapshots", None, async |ctx| {
            if repositories.len() > 128 {
                return Err(fixed(
                    ErrorKind::LimitExceeded,
                    "At most 128 repositories per project read.",
                    false,
                ));
            }
            // Every acquired lane waits for its own read, also after a cancel.
            let reads = repositories.into_iter().map(async |repository| {
                let common_dir = PathBuf::from(&repository.common_dir);
                let result = self
                    .inner
                    .lanes
                    .in_read_lane(&ctx, &common_dir, async |ctx| {
                        self.admitted_status(&ctx, repository.clone(), include_ignored)
                            .await
                    })
                    .await;
                ProjectResult {
                    snapshot: result.map_err(project_error),
                    repository,
                }
            });
            Ok(join_all(reads).await)
        })
        .await
    }

    /// The caller holds this repository's lane.
    async fn admitted_status(
        &self,
        ctx: &GitCtx,
        repository: Repository,
        include_ignored: bool,
    ) -> Result<RepositoryStatus, ErrorDetail> {
        let batched = self
            .inner
            .batcher
            .enqueue(repository.clone(), include_ignored, &ctx.cancel)
            .await;
        let snapshot = match batched {
            // Only this diagnostic authorizes the isolated route.
            Err(error) if error.category == ErrorKind::IsolationRequired => {
                let options = IsolatedOptions {
                    include_ignored,
                    timeout: None,
                };
                let read = self.inner.isolated.read(&repository, options, &ctx.cancel);
                run_isolated_read(&ctx.cancel, read).await?
            }
            result => result?,
        };
        Ok(repository_status(snapshot))
    }

    pub async fn is_repository(&self, ctx: &GitCtx, repo_dir: &Path) -> Result<bool, ErrorDetail> {
        let result = self
            .owned(ctx, "repository-info", Some(repo_dir), async |_| {
                let info = read::repository_info(&utf8(repo_dir)?).await?;
                Ok(!info.bare && info.work_dir.is_some())
            })
            .await;
        match result {
            Err(error) if error.category == ErrorKind::NotRepository => Ok(false),
            result => result,
        }
    }

    pub async fn metadata(
        &self,
        ctx: &GitCtx,
        repo_dir: &Path,
        options: MetadataOptions,
    ) -> Result<Metadata, ErrorDetail> {
        self.owned(ctx, "metadata", Some(repo_dir), async |ctx| {
            let path = utf8(repo_dir)?;
            self.inner
                .lanes
                .in_lane(&ctx, repo_dir, false, async |ctx| {
                    let metadata = run_scheduled(&ctx.cancel, ctx.deadline, |cancel| {
                        let (path, options) = (path.clone(), options.clone());
                        async move { read::metadata(&path, options, &cancel).await }
                    })
                    .await?;
                    Ok(self.normalize_metadata(metadata))
                })
                .await
        })
        .await
    }

    /// Metadata and status under one lane.
    pub async fn snapshot(
        &self,
        ctx: &GitCtx,
        repo_dir: &Path,
        include_ignored: bool,
    ) -> Result<Snapshot, ErrorDetail> {
        self.owned(ctx, "snapshot", Some(repo_dir), async |ctx| {
            let path = utf8(repo_dir)?;
            self.inner
                .lanes
                .in_lane(&ctx, repo_dir, false, async |ctx| {
                    let options = MetadataOptions {
                        recent_commit_limit: 10,
                        stash_limit: 1000,
                        ..MetadataOptions::default()
                    };
                    // The identity lookups stay inside the admission, so that
                    // uncancellable OS calls are bounded too.
                    let (metadata, repository) =
                        run_scheduled(&ctx.cancel, ctx.deadline, |cancel| {
                            let (path, options) = (path.clone(), options.clone());
                            let (ctx, repo_dir) = (ctx.clone(), repo_dir.to_path_buf());
                            async move {
                                let metadata = read::metadata(&path, options, &cancel).await?;
                                let repository = identity(&ctx, &repo_dir, Some(&metadata)).await?;
                                Ok((metadata, repository))
                            }
                        })
                        .await?;
                    let status = self
                        .admitted_status(&ctx, repository, include_ignored)
                        .await?
                        .status;
                    let mut metadata = self.normalize_metadata(metadata);
                    metadata.head_oid = status.head_oid;
                    metadata.branch = status.branch;
                    Ok::<_, ErrorDetail>(Snapshot {
                        metadata,
                        files: status.files,
                    })
                })
                .await
        })
        .await
    }

    /// Status without the refs, commits and stashes a snapshot reads first.
    pub async fn status_snapshot(
        &self,
        ctx: &GitCtx,
        repo_dir: &Path,
        include_ignored: bool,
    ) -> Result<StatusSnapshot, ErrorDetail> {
        self.owned(ctx, "status-snapshot", Some(repo_dir), async |ctx| {
            self.inner
                .lanes
                .in_lane(&ctx, repo_dir, false, async |ctx| {
                    let repository = identity(&ctx, repo_dir, None).await?;
                    let status = self
                        .admitted_status(&ctx, repository, include_ignored)
                        .await?;
                    Ok::<_, ErrorDetail>(status.status)
                })
                .await
        })
        .await
    }

    pub async fn is_ancestor(
        &self,
        ctx: &GitCtx,
        repo_dir: &Path,
        ancestor: &str,
        descendant: &str,
    ) -> Result<bool, ErrorDetail> {
        self.owned(ctx, "ancestry", Some(repo_dir), async |_| {
            let found = read::ancestry(&utf8(repo_dir)?, ancestor, descendant).await?;
            Ok(found.is_ancestor)
        })
        .await
    }

    /// Whether the current branch had commits of its own and they are in `base`.
    pub async fn is_merged(
        &self,
        ctx: &GitCtx,
        repo_dir: &Path,
        base: &str,
    ) -> Result<bool, ErrorDetail> {
        self.owned(ctx, "is-merged", Some(repo_dir), async |_| {
            read::is_merged(&utf8(repo_dir)?, base).await
        })
        .await
    }

    pub async fn resolve_revision(
        &self,
        ctx: &GitCtx,
        repo_dir: &Path,
        revision: &str,
    ) -> Result<String, ErrorDetail> {
        self.owned(ctx, "resolve-revision", Some(repo_dir), async |_| {
            read::resolve_revision(&utf8(repo_dir)?, revision).await
        })
        .await
    }

    /// Commits on HEAD that no ref of `remote` contains.
    pub async fn count_unpublished(
        &self,
        ctx: &GitCtx,
        repo_dir: &Path,
        remote: &str,
    ) -> Result<u32, ErrorDetail> {
        self.owned(ctx, "unpublished-count", Some(repo_dir), async |_| {
            read::count_unpublished(&utf8(repo_dir)?, remote).await
        })
        .await
    }

    pub async fn validate_branch_name(
        &self,
        ctx: &GitCtx,
        name: &str,
    ) -> Result<bool, ErrorDetail> {
        self.owned(ctx, "validate-branch", None, async |_| {
            Ok(git::validate_branch_name(name).unwrap_or(false))
        })
        .await
    }

    pub async fn file_diff(
        &self,
        ctx: &GitCtx,
        repo_dir: &Path,
        original: DocumentSource,
        modified: DocumentSource,
    ) -> Result<FileDiff, ErrorDetail> {
        self.owned(ctx, "file-diff", Some(repo_dir), async |_| {
            read::file_diff(&utf8(repo_dir)?, original, modified).await
        })
        .await
    }

    fn normalize_metadata(&self, snapshot: MetadataSnapshot) -> Metadata {
        let now = (self.inner.now)()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs() as i64);
        Metadata {
            head_oid: snapshot.head_oid,
            branch: branch(
                snapshot.head_branch,
                snapshot.detached,
                snapshot.upstream,
                snapshot.ahead,
                snapshot.behind,
            ),
            refs: snapshot.refs,
            remotes: snapshot.remotes,
            recent_commits: snapshot
                .recent_commits
                .into_iter()
                .map(|commit| GitRecentCommit {
                    hash: commit.oid.chars().take(7).collect(),
                    subject: commit.subject,
                    relative_date: relative_date(commit.timestamp_seconds, now),
                })
                .collect(),
            stashes: snapshot
                .stashes
                .into_iter()
                .map(|stash| GitStashEntry {
                    index: u64::from(stash.index),
                    ref_: format!("stash@{{{}}}", stash.index),
                    hash: stash.oid,
                    message: stash.message,
                    relative_date: relative_date(stash.timestamp_seconds, now),
                })
                .collect(),
        }
    }
}

fn utf8(path: &Path) -> Result<String, ErrorDetail> {
    path.to_str().map(str::to_string).ok_or_else(|| {
        fixed(
            ErrorKind::Unsupported,
            "non-UTF-8 paths are unsupported",
            false,
        )
    })
}

/// The descriptor of the checkout at `repo_dir`, checked against the held lane
/// and, after a metadata read, against what that read saw.
async fn identity(
    ctx: &GitCtx,
    repo_dir: &Path,
    metadata: Option<&MetadataSnapshot>,
) -> Result<Repository, ErrorDetail> {
    let work_dir = match metadata {
        Some(metadata) => Some((
            metadata.git_dir.clone(),
            metadata.work_dir.clone().ok_or_else(|| {
                fixed(
                    ErrorKind::Unsupported,
                    "A worktree is required for Git status.",
                    false,
                )
            })?,
        )),
        None => None,
    };
    let path = repo_dir.to_path_buf();
    let (identity, actual, seen) = tokio::task::spawn_blocking(move || {
        let identity = canonical_git_identity(&path).map_err(lane_error)?;
        let actual = nerve_compat::path::realpath(&path).map_err(io_error)?;
        let seen = match work_dir {
            Some((git_dir, work_dir)) => Some((
                nerve_compat::path::realpath(git_dir).map_err(io_error)?,
                nerve_compat::path::realpath(work_dir).map_err(io_error)?,
            )),
            None => None,
        };
        Ok::<_, ErrorDetail>((identity, actual, seen))
    })
    .await
    .map_err(|error| lane_error(error.to_string()))??;
    ctx.assert_read_lane(&identity.common_dir)?;
    if let Some((git_dir, work_dir)) = seen
        && (!same_path(&git_dir, &identity.git_dir) || !same_path(&work_dir, &actual))
    {
        return Err(fixed(
            ErrorKind::Io,
            "Git repository identity changed during read.",
            true,
        ));
    }
    Ok(Repository {
        relative_path: ".".to_string(),
        work_dir: utf8(&actual)?,
        git_dir: utf8(&identity.git_dir)?,
        common_dir: utf8(&identity.common_dir)?,
    })
}

/// Native messages do not reach clients of a project read.
fn project_error(error: ErrorDetail) -> ErrorDetail {
    if error.message == QUEUE_FULL {
        return fixed(
            ErrorKind::LimitExceeded,
            "Git read queue is full. Retry after other work finishes.",
            true,
        );
    }
    fixed(
        error.category,
        "Repository could not be read.",
        error.retryable,
    )
}

fn branch(
    head: Option<String>,
    detached: bool,
    upstream: Option<String>,
    ahead: Option<u32>,
    behind: Option<u32>,
) -> BranchState {
    let tracked = upstream.is_some();
    BranchState {
        head,
        detached,
        upstream,
        ahead: tracked.then(|| ahead.unwrap_or(0)),
        behind: tracked.then(|| behind.unwrap_or(0)),
    }
}

fn repository_status(snapshot: ProjectSnapshot) -> RepositoryStatus {
    RepositoryStatus {
        status: StatusSnapshot {
            head_oid: snapshot.head_oid,
            branch: branch(
                snapshot.branch,
                snapshot.detached,
                snapshot.upstream,
                snapshot.ahead,
                snapshot.behind,
            ),
            files: snapshot.files.into_iter().map(file_change).collect(),
        },
        counts: snapshot.counts,
        in_progress: snapshot.in_progress,
    }
}

fn file_change(file: FileStatus) -> GitFileChange {
    let code = |value: &str| status_code(value.chars().next());
    let staged = !matches!(file.index.as_str(), " " | "?" | "!");
    let mut path = file.path;
    if path.ends_with('/') {
        path.pop();
    }
    GitFileChange {
        path,
        renamed_from: file.renamed_from.filter(|from| !from.is_empty()),
        index: code(&file.index),
        worktree: code(&file.worktree),
        staged,
        untracked: file.untracked,
    }
}

fn relative_date(timestamp_seconds: i64, now_seconds: i64) -> String {
    let seconds = (now_seconds - timestamp_seconds).max(0);
    let (minutes, hours, days) = (seconds / 60, seconds / 3_600, seconds / 86_400);
    let months = days / 30;
    match () {
        () if seconds < 60 => format!("{seconds}s ago"),
        () if minutes < 60 => format!("{minutes}m ago"),
        () if hours < 24 => format!("{hours}h ago"),
        () if days < 30 => format!("{days}d ago"),
        () if months < 12 => format!("{months}mo ago"),
        () => format!("{}y ago", months / 12),
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
