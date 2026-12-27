//! The repository command boundary of the workbench. Every method takes the
//! caller's [`GitCtx`]: the lane it may hold, its cancellation and deadline.

mod branches;
mod diff;
mod github;
mod github_sync;
mod project;
mod remote;
mod stash;
mod summary;
mod worktree;

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::FutureExt;
use nerve_contracts::{
    GitMutationResponse, GitOverviewResponse, GitRepoSummary, GithubIssueSummary, Project,
};
use nerve_git::cli::{
    CommandObservation, CommandOptions, CommandOutput, GitError, GitWorkflowError, Program,
    run_observed,
};
use nerve_git::git::read::ReaderLaunch;
use nerve_git::lanes::{GitCtx, GitIdentity, GitLanes, canonical_git_identity};
use tokio::time::Instant;

pub use github_sync::{PrAvailability, PrSummaries, ProbeHead, PullProbeRow};
pub use remote::{BACKGROUND_FETCH_ENV, BackgroundFetch};

use super::Error;
use super::coalescer::Coalescer;
use super::metadata_cache::{MetadataCache, RemoteState, StableMetadata, remote_state};
use super::paths;
use super::project_cache::ProjectCache;
use super::read::{GitReads, ReadObserver};
use crate::ServiceError;
use crate::github::api::{GithubApi, TokenProvider};
use crate::github::cache::RemoteCache;
use crate::ports::Projects;

const STABLE_METADATA_TTL: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub struct OverviewObservation {
    pub project_id: String,
    pub relative_path: String,
    pub duration: Duration,
    pub succeeded: bool,
}

/// Diagnostics; they never affect an operation.
#[derive(Clone, Default)]
pub struct GitObservers {
    pub command: Option<Arc<dyn Fn(CommandObservation) + Send + Sync>>,
    pub read: Option<ReadObserver>,
    pub overview: Option<Arc<dyn Fn(OverviewObservation) + Send + Sync>>,
}

struct Inner {
    projects: Arc<dyn Projects>,
    lanes: GitLanes,
    reads: GitReads,
    github: GithubApi,
    issues: RemoteCache<Vec<GithubIssueSummary>>,
    cache_listeners: CacheListeners,
    observers: GitObservers,
    metadata: MetadataCache,
    project_reads: ProjectCache<project::ProjectRead>,
    overviews: Coalescer<GitOverviewResponse>,
    summaries: Coalescer<GitRepoSummary>,
}

/// A remote list finished loading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteCacheChange {
    pub project_id: String,
    /// `issues` or `pull_requests`.
    pub source: &'static str,
}

type CacheListener = Arc<dyn Fn(RemoteCacheChange) + Send + Sync>;
type CacheListeners = Arc<Mutex<Vec<CacheListener>>>;

fn announce(listeners: &CacheListeners, change: &RemoteCacheChange) {
    let listeners = listeners
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    for listener in listeners {
        listener(change.clone());
    }
}

/// `gh auth token`, outside every lane.
fn gh_token(lanes: GitLanes, observers: GitObservers) -> TokenProvider {
    Arc::new(move |hostname, cancel| {
        let (lanes, observers) = (lanes.clone(), observers.clone());
        async move {
            let observe = |observation: CommandObservation| {
                if let Some(observer) = &observers.command {
                    observer(observation);
                }
            };
            let args = ["auth", "token", "--hostname", &hostname].map(str::to_string);
            let cwd = std::env::current_dir().map_err(|error| error.to_string())?;
            run_observed(
                &lanes,
                &GitCtx::new(cancel),
                &observe,
                Program::Gh,
                &cwd,
                &args,
                CommandOptions::default(),
            )
            .await
            .map(|output| output.stdout)
            .map_err(|error| error.to_string())
        }
        .boxed()
    })
}

#[derive(Clone)]
pub struct GitService {
    inner: Arc<Inner>,
}

pub(crate) fn other(message: impl ToString) -> Error {
    GitError::Other(message.to_string()).into()
}

/// Runs blocking file system work.
pub(crate) async fn blocking<T: Send + 'static>(
    run: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    tokio::task::spawn_blocking(run).await.map_err(other)?
}

/// A failed command becomes a refusal that carries it.
pub(crate) fn map_git<T>(result: Result<T, Error>) -> Result<T, Error> {
    match result {
        Err(Error::Git(GitError::Command(error))) => Err(GitError::Workflow(
            GitWorkflowError::new(409, "GIT_COMMAND_FAILED", error.to_string()).caused_by(*error),
        )
        .into()),
        result => result,
    }
}

/// `.` and `..` applied by name.
fn lexical(base: &Path, path: &str) -> PathBuf {
    let mut result = PathBuf::new();
    let joined = if path == "." {
        base.to_path_buf()
    } else {
        base.join(path)
    };
    for component in joined.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                result.pop();
            }
            other => result.push(other),
        }
    }
    result
}

impl GitService {
    pub fn new(
        projects: Arc<dyn Projects>,
        lanes: GitLanes,
        reader: ReaderLaunch,
        observers: GitObservers,
    ) -> Self {
        let token = gh_token(lanes.clone(), observers.clone());
        let github = GithubApi::new(lanes.clone(), token, None);
        Self::with_github(projects, lanes, reader, observers, github)
    }

    /// With another API client; tests use a local server.
    pub fn with_github(
        projects: Arc<dyn Projects>,
        lanes: GitLanes,
        reader: ReaderLaunch,
        observers: GitObservers,
        github: GithubApi,
    ) -> Self {
        let reads = GitReads::new(lanes.clone(), reader, observers.read.clone());
        let cache_listeners = CacheListeners::default();
        let listeners = cache_listeners.clone();
        let issues = RemoteCache::new(move |(project_id, _): &(String, String)| {
            announce(
                &listeners,
                &RemoteCacheChange {
                    project_id: project_id.clone(),
                    source: "issues",
                },
            );
        });
        Self {
            inner: Arc::new(Inner {
                projects,
                lanes,
                metadata: MetadataCache::new(reads.clone(), STABLE_METADATA_TTL),
                reads,
                github,
                issues,
                cache_listeners,
                observers,
                project_reads: ProjectCache::default(),
                overviews: Coalescer::new(|overview| overview.stale = Some(true)),
                summaries: Coalescer::new(|_| {}),
            }),
        }
    }

    /// Hears every finished load of a remote list.
    pub fn on_remote_cache_changed(
        &self,
        listener: impl Fn(RemoteCacheChange) + Send + Sync + 'static,
    ) {
        self.inner
            .cache_listeners
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(Arc::new(listener));
    }

    pub fn lanes(&self) -> &GitLanes {
        &self.inner.lanes
    }

    pub fn reads(&self) -> &GitReads {
        &self.inner.reads
    }

    /// Rejects new work, cancels reads and waits for them.
    pub async fn close(&self) {
        let inner = &self.inner;
        inner
            .cache_listeners
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        tokio::join!(
            inner.issues.close(),
            inner.github.close(),
            inner.overviews.close(),
            inner.summaries.close(),
            inner.project_reads.close(),
            inner.metadata.close(),
            inner.reads.close(),
        );
    }

    pub fn project(&self, project_id: &str) -> Result<Project, Error> {
        self.inner.projects.get(project_id).ok_or_else(|| {
            ServiceError::internal(format!("Project not found: {project_id}")).into()
        })
    }

    pub fn repo_name(&self, project_id: &str, relative_path: &str) -> Result<String, Error> {
        if relative_path == "." {
            return Ok(self.project(project_id)?.name);
        }
        Ok(Path::new(relative_path)
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned()))
    }

    /// Resolves a repository directory and keeps it inside the project.
    pub async fn resolve_repo_dir(
        &self,
        project_id: &str,
        relative_path: &str,
    ) -> Result<PathBuf, Error> {
        let directory = self.project(project_id)?.directory;
        let relative = relative_path.to_string();
        blocking(move || {
            let root = nerve_compat::path::realpath(directory).map_err(other)?;
            let target = lexical(&root, &relative);
            let mut existing = target.as_path();
            let mut suffix = Vec::new();
            while !existing.exists()
                && let (Some(parent), Some(name)) = (existing.parent(), existing.file_name())
            {
                suffix.push(name);
                existing = parent;
            }
            let mut resolved = nerve_compat::path::realpath(existing).map_err(other)?;
            resolved.extend(suffix.into_iter().rev());
            if !resolved.starts_with(&root) {
                return Err(Error::workflow(
                    400,
                    "GIT_REPO_OUT_OF_SCOPE",
                    "Repository path is outside the project directory.",
                ));
            }
            Ok(resolved)
        })
        .await
    }

    /// Runs `git` or `gh` in the repository lane.
    pub(crate) async fn run(
        &self,
        ctx: &GitCtx,
        program: Program,
        cwd: &Path,
        args: &[&str],
        options: CommandOptions,
    ) -> Result<CommandOutput, Error> {
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
        let observe = |observation: CommandObservation| {
            if let Some(observer) = &self.inner.observers.command {
                observer(observation);
            }
        };
        Ok(run_observed(
            &self.inner.lanes,
            ctx,
            &observe,
            program,
            cwd,
            &args,
            options,
        )
        .await?)
    }

    pub async fn run_git(
        &self,
        ctx: &GitCtx,
        cwd: &Path,
        args: &[&str],
    ) -> Result<CommandOutput, Error> {
        self.run(ctx, Program::Git, cwd, args, CommandOptions::default())
            .await
    }

    pub async fn is_repo(&self, ctx: &GitCtx, dir: &Path) -> bool {
        self.inner
            .reads
            .is_repository(ctx, dir)
            .await
            .unwrap_or(false)
    }

    pub async fn stable_metadata(
        &self,
        ctx: &GitCtx,
        repo_dir: &Path,
    ) -> Result<Arc<StableMetadata>, Error> {
        self.inner.metadata.get(ctx, repo_dir).await
    }

    pub fn invalidate_stable_metadata(&self, repo_dir: &Path) {
        self.inner.metadata.invalidate(repo_dir);
    }

    /// Nothing is known when the repository cannot be read.
    pub async fn repo_remote_state(&self, ctx: &GitCtx, repo_dir: &Path) -> RemoteState {
        match self
            .inner
            .reads
            .metadata(ctx, repo_dir, Default::default())
            .await
        {
            Ok(metadata) => remote_state(&metadata),
            Err(_) => RemoteState::default(),
        }
    }

    pub async fn ensure_github_remote(&self, ctx: &GitCtx, repo_dir: &Path) -> Result<(), Error> {
        let stable = self.stable_metadata(ctx, repo_dir).await?;
        if !stable.remote_state.has_remote {
            return Err(Error::workflow(
                409,
                "GH_NO_REMOTE",
                "This repository does not have a remote configured.",
            ));
        }
        if stable.remote_state.github_repository.is_none() {
            return Err(Error::workflow(
                409,
                "GH_NO_GITHUB_REMOTE",
                "This repository does not have a GitHub remote configured.",
            ));
        }
        Ok(())
    }

    /// `uncertain` marks running reads stale without interrupting them.
    pub fn invalidate_project_reads(&self, project_id: &str, uncertain: bool) {
        self.inner.project_reads.invalidate(project_id, uncertain);
        self.inner.overviews.invalidate(project_id, uncertain, None);
        if uncertain {
            return;
        }
        // A removed project still invalidates its project read generation above.
        if let Ok(project) = self.project(project_id)
            && let Ok(root) = nerve_compat::path::realpath(project.directory)
        {
            self.inner.metadata.invalidate_within(&root);
        }
    }

    /// A change in one repository supersedes only its own reads; project-wide
    /// caches are marked stale.
    pub async fn invalidate_repo_reads(
        &self,
        project_id: &str,
        relative_path: &str,
        uncertain: bool,
    ) {
        let Ok(dir) = self.resolve_repo_dir(project_id, relative_path).await else {
            self.invalidate_project_reads(project_id, uncertain);
            return;
        };
        self.inner.project_reads.invalidate(project_id, true);
        self.inner
            .overviews
            .invalidate(project_id, uncertain, Some(&dir));
        self.inner
            .summaries
            .invalidate(project_id, uncertain, Some(&dir));
        if !uncertain {
            self.inner.metadata.invalidate(&dir);
        }
    }

    /// The summary after a mutation.
    pub(crate) async fn mutated(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        repo_dir: &Path,
    ) -> Result<GitMutationResponse, Error> {
        let name = self.repo_name(project_id, relative_path)?;
        Ok(GitMutationResponse {
            repo: self
                .summarize_repo(ctx, repo_dir, relative_path, &name, None)
                .await?,
        })
    }

    /// The repository's `.git` directory and the one its worktrees share.
    pub(crate) async fn identity(&self, repo_dir: &Path) -> Result<GitIdentity, Error> {
        let dir = repo_dir.to_path_buf();
        blocking(move || canonical_git_identity(&dir).map_err(other)).await
    }

    /// Those of `repos` that are primary checkouts; unreadable ones are kept, so
    /// that they fail as before.
    pub async fn primary_worktree_repos(
        &self,
        project_id: &str,
        repos: Vec<String>,
    ) -> Vec<String> {
        let mut kept = Vec::new();
        for repo in repos {
            let primary = async {
                let dir = self.resolve_repo_dir(project_id, &repo).await?;
                let identity = self.identity(&dir).await?;
                Ok::<_, Error>(paths::same(&identity.git_dir, &identity.common_dir))
            }
            .await;
            if primary.unwrap_or(true) {
                kept.push(repo);
            }
        }
        kept
    }

    /// Branch status from one status read, the rest from the stable metadata.
    pub async fn repo_summary(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
    ) -> Result<GitRepoSummary, Error> {
        let cwd = self.resolve_repo_dir(project_id, relative_path).await?;
        if ctx.holds_lane() {
            return self.read_summary(ctx, project_id, relative_path).await;
        }
        let summary = self
            .inner
            .summaries
            .read(project_id, cwd.clone(), |cancel| {
                let (service, cwd) = (self.clone(), cwd.clone());
                let (project, path) = (project_id.to_string(), relative_path.to_string());
                async move {
                    let lanes = service.inner.lanes.clone();
                    lanes
                        .in_lane(&GitCtx::new(cancel), &cwd, false, async |ctx| {
                            service.read_summary(&ctx, &project, &path).await
                        })
                        .await
                }
                .boxed()
            })
            .await?;
        Ok(summary.as_ref().clone())
    }

    pub async fn overview(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
    ) -> Result<GitOverviewResponse, Error> {
        let cwd = self.resolve_repo_dir(project_id, relative_path).await?;
        if ctx.holds_lane() {
            return self.read_overview(ctx, project_id, relative_path).await;
        }
        let overview = self
            .inner
            .overviews
            .read(project_id, cwd.clone(), |cancel| {
                let (service, cwd) = (self.clone(), cwd.clone());
                let (project, path) = (project_id.to_string(), relative_path.to_string());
                async move {
                    let lanes = service.inner.lanes.clone();
                    lanes
                        .in_lane(&GitCtx::new(cancel), &cwd, false, async |ctx| {
                            service.read_overview(&ctx, &project, &path).await
                        })
                        .await
                }
                .boxed()
            })
            .await?;
        Ok(overview.as_ref().clone())
    }

    async fn read_overview(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
    ) -> Result<GitOverviewResponse, Error> {
        let started = Instant::now();
        let result = self.build_overview(ctx, project_id, relative_path).await;
        if let Some(observer) = &self.inner.observers.overview {
            observer(OverviewObservation {
                project_id: project_id.to_string(),
                relative_path: relative_path.to_string(),
                duration: started.elapsed(),
                succeeded: result.is_ok(),
            });
        }
        result
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
