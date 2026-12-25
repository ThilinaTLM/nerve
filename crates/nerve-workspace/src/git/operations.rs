//! Tracked git operations: acknowledged at once, run in the repository lane and
//! reported to Activity. Memory only.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use async_trait::async_trait;
use futures::future::{BoxFuture, FutureExt, join_all};
use nerve_contracts::{
    ActivityProgress, ActivityScope, GitOperationBulkStartParams, GitOperationBulkStartParamsKind,
    GitOperationBulkStartResult, GitOperationCancelResult, GitOperationStartParams,
    GitOperationStartResult,
};
use nerve_git::cli::{GitError, GitProgress, NETWORK_DEADLINE, safe_git_failure};
use nerve_git::lanes::{GitCtx, GitLanes};
use tokio::sync::watch;
use tokio::time::{Instant, sleep};
use tokio_util::sync::CancellationToken;

use super::Error;
use super::activity::{GitActivities, GitActivity};
use crate::ServiceError;
use crate::activity::{ActivityActions, ActivityStart, Progress};

const BULK_LIMIT: usize = 100;
const CLOSING: &str = "Git operations are shutting down";
const NOT_CANCELLABLE: &str = "Git operation is no longer cancellable.";

/// The repository side of a tracked operation.
#[async_trait]
pub trait OperationRepositories: Send + Sync + 'static {
    fn lanes(&self) -> &GitLanes;
    fn project_name(&self, project_id: &str) -> Result<String, Error>;
    /// Fails for a path outside the project.
    async fn resolve_repo_dir(&self, project_id: &str, repo: &str) -> Result<PathBuf, Error>;
    async fn primary_worktree_repos(&self, project_id: &str, repos: Vec<String>) -> Vec<String>;
    /// One operation, under the lane, cancellation and deadline of `ctx`.
    async fn run(&self, ctx: &GitCtx, operation: &Operation) -> Result<(), Error>;
    async fn close_remote_caches(&self);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OperationKind {
    Fetch,
    Pull,
    Push,
    Sync,
    SwitchBaseAndPull { base_branch: Option<String> },
    Checkout { number: u64 },
    Clone { remote_url: String },
}

impl OperationKind {
    fn name(&self) -> &'static str {
        match self {
            Self::Fetch => "fetch",
            Self::Pull => "pull",
            Self::Push => "push",
            Self::Sync => "sync",
            Self::SwitchBaseAndPull { .. } => "switchBaseAndPull",
            Self::Checkout { .. } => "checkout",
            Self::Clone { .. } => "clone",
        }
    }

    fn label(&self) -> &'static str {
        match self {
            Self::Fetch => "Fetch",
            Self::Pull => "Pull",
            Self::Push => "Push",
            Self::Sync => "Sync",
            Self::SwitchBaseAndPull { .. } => "Switch to base and pull",
            Self::Checkout { .. } => "Check out PR",
            Self::Clone { .. } => "Clone",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Operation {
    pub project_id: String,
    pub repo: String,
    pub kind: OperationKind,
}

impl Operation {
    /// Only the operation and the repository, never a remote URL. The project
    /// root is implied by the project.
    fn title(&self) -> String {
        let number = match self.kind {
            OperationKind::Checkout { number } if number > 0 => format!(" #{number}"),
            _ => String::new(),
        };
        let repo = if self.repo == "." {
            String::new()
        } else {
            format!(" · {}", self.repo)
        };
        format!("{}{number}{repo}", self.kind.label())
    }

    fn validate(&self) -> Result<(), ServiceError> {
        match &self.kind {
            OperationKind::Checkout { number: 0 } => {
                Err(ServiceError::internal("A pull request number is required"))
            }
            OperationKind::Clone { remote_url } if remote_url.trim().is_empty() => {
                Err(ServiceError::internal("A clone remote is required"))
            }
            _ => Ok(()),
        }
    }
}

impl From<GitOperationStartParams> for Operation {
    fn from(params: GitOperationStartParams) -> Self {
        use nerve_contracts::GitOperationStartParamsVariant0Kind as Plain;
        let (project_id, repo, kind) = match params {
            GitOperationStartParams::Variant0(p) => (
                p.project_id,
                p.repo,
                match p.kind {
                    Plain::Fetch => OperationKind::Fetch,
                    Plain::Pull => OperationKind::Pull,
                    Plain::Push => OperationKind::Push,
                    Plain::Sync => OperationKind::Sync,
                },
            ),
            GitOperationStartParams::Variant1(p) => (
                p.project_id,
                p.repo,
                OperationKind::SwitchBaseAndPull {
                    base_branch: p.base_branch,
                },
            ),
            GitOperationStartParams::Variant2(p) => (
                p.project_id,
                p.repo,
                OperationKind::Checkout { number: p.number },
            ),
            GitOperationStartParams::Variant3(p) => (
                p.project_id,
                p.repo,
                OperationKind::Clone {
                    remote_url: p.remote_url,
                },
            ),
        };
        Self {
            project_id,
            repo,
            kind,
        }
    }
}

fn bulk_kind(kind: GitOperationBulkStartParamsKind) -> OperationKind {
    match kind {
        GitOperationBulkStartParamsKind::Fetch => OperationKind::Fetch,
        GitOperationBulkStartParamsKind::Pull => OperationKind::Pull,
        GitOperationBulkStartParamsKind::SwitchBaseAndPull => {
            OperationKind::SwitchBaseAndPull { base_branch: None }
        }
    }
}

struct Running {
    cancel: CancellationToken,
    activity: Arc<dyn GitActivity>,
    /// Out of the lane queue.
    started: Arc<AtomicBool>,
    /// Of a bulk operation.
    children: Option<Vec<String>>,
    /// Closes when the operation settled.
    done: watch::Receiver<Option<bool>>,
}

impl Running {
    fn stop_offering_cancel(&self) {
        self.activity.progress(Progress {
            queued: !self.started.load(Ordering::Acquire),
            cancellable: Some(false),
            ..Progress::default()
        });
    }
}

struct Inner {
    git: Arc<dyn OperationRepositories>,
    activities: Arc<dyn GitActivities>,
    deadline: Duration,
    closing: AtomicBool,
    running: Mutex<HashMap<String, Running>>,
}

#[derive(Clone)]
pub struct GitOperations {
    inner: Arc<Inner>,
}

enum Retried {
    One(Operation),
    Bulk(GitOperationBulkStartParams),
}

/// The buttons of one activity.
struct Actions {
    inner: Weak<Inner>,
    id: String,
    retried: Retried,
}

#[async_trait]
impl ActivityActions for Actions {
    fn can_cancel(&self) -> bool {
        true
    }
    fn can_retry(&self) -> bool {
        true
    }
    async fn cancel(&self) -> Result<bool, ServiceError> {
        Ok(self
            .inner
            .upgrade()
            .is_some_and(|inner| GitOperations { inner }.cancel(&self.id).accepted))
    }
    async fn retry(&self) -> Result<String, ServiceError> {
        let Some(inner) = self.inner.upgrade() else {
            return Err(ServiceError::internal(CLOSING));
        };
        let operations = GitOperations { inner };
        Ok(match &self.retried {
            Retried::One(operation) => operations.start(operation.clone()).await?.operation_id,
            Retried::Bulk(params) => operations.start_bulk(params.clone()).await?.operation_id,
        })
    }
}

fn new_id() -> String {
    format!("git_{}", uuid::Uuid::new_v4())
}

fn unique(repos: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    repos
        .iter()
        .filter(|repo| seen.insert(repo.as_str()))
        .cloned()
        .collect()
}

impl GitOperations {
    pub fn new(
        git: Arc<dyn OperationRepositories>,
        activities: Arc<dyn GitActivities>,
        deadline: Option<Duration>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                git,
                activities,
                deadline: deadline.unwrap_or(NETWORK_DEADLINE),
                closing: AtomicBool::new(false),
                running: Mutex::default(),
            }),
        }
    }

    fn running(&self) -> MutexGuard<'_, HashMap<String, Running>> {
        self.inner
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn closing(&self) -> bool {
        self.inner.closing.load(Ordering::Acquire)
    }

    fn admit(&self) -> Result<(), ServiceError> {
        if self.closing() {
            return Err(ServiceError::internal(CLOSING));
        }
        Ok(())
    }

    /// Validates and acknowledges; the work runs on.
    pub async fn start(
        &self,
        operation: Operation,
    ) -> Result<GitOperationStartResult, ServiceError> {
        self.start_child(operation, None).await
    }

    async fn start_child(
        &self,
        operation: Operation,
        parent_id: Option<String>,
    ) -> Result<GitOperationStartResult, ServiceError> {
        self.admit()?;
        let git = self.inner.git.clone();
        let dir = git
            .resolve_repo_dir(&operation.project_id, &operation.repo)
            .await?;
        operation.validate()?;
        let id = new_id();
        let activity = self.inner.activities.start(
            ActivityStart {
                id: Some(id.clone()),
                parent_id,
                kind: format!("git.{}", operation.kind.name()),
                title: operation.title(),
                scope: Some(ActivityScope {
                    project_id: Some(operation.project_id.clone()),
                    project_name: Some(git.project_name(&operation.project_id)?),
                    repository_path: Some(operation.repo.clone()),
                }),
                queued: true,
                ..ActivityStart::default()
            },
            Arc::new(Actions {
                inner: Arc::downgrade(&self.inner),
                id: id.clone(),
                retried: Retried::One(operation.clone()),
            }),
        )?;
        let cancel = CancellationToken::new();
        let started = Arc::new(AtomicBool::new(false));
        let (done, settled) = watch::channel(None);
        self.running().insert(
            id.clone(),
            Running {
                cancel: cancel.clone(),
                activity: activity.clone(),
                started: started.clone(),
                children: None,
                done: settled,
            },
        );
        let this = self.clone();
        let task_id = id.clone();
        tokio::spawn(async move {
            let succeeded = this
                .execute(operation, dir, &task_id, activity, cancel, started)
                .await;
            this.running().remove(&task_id);
            done.send_replace(Some(succeeded));
        });
        Ok(GitOperationStartResult { operation_id: id })
    }

    fn execute(
        &self,
        operation: Operation,
        dir: PathBuf,
        id: &str,
        activity: Arc<dyn GitActivity>,
        cancel: CancellationToken,
        started: Arc<AtomicBool>,
    ) -> BoxFuture<'static, bool> {
        let inner = self.inner.clone();
        let mut ctx = GitCtx::new(cancel.clone());
        ctx.activity_id = Some(id.to_owned());
        let progress = activity.clone();
        ctx.progress = Some(Arc::new(move |update: GitProgress| {
            progress.progress(Progress {
                phase: Some(update.phase),
                progress: update.completed.map(|completed| ActivityProgress {
                    completed: f64::from(completed),
                    total: 100.0,
                }),
                ..Progress::default()
            });
        }));
        async move {
            let timed_out = Arc::new(AtomicBool::new(false));
            let lanes = inner.git.lanes().clone();
            let creation = matches!(operation.kind, OperationKind::Clone { .. });
            let run = {
                let (inner, activity, timed_out) =
                    (inner.clone(), activity.clone(), timed_out.clone());
                let cancel = cancel.clone();
                async move |mut ctx: GitCtx| -> Result<(), Error> {
                    if cancel.is_cancelled() {
                        return Err(GitError::Cancelled.into());
                    }
                    ctx.deadline = Some(Instant::now() + inner.deadline);
                    started.store(true, Ordering::Release);
                    let message = matches!(
                        operation.kind,
                        OperationKind::Push | OperationKind::Sync
                    )
                    .then(|| "Cancelling may not undo remote updates.".to_owned());
                    activity.progress(Progress {
                        message,
                        ..Progress::default()
                    });
                    let work = inner.git.run(&ctx, &operation);
                    tokio::pin!(work);
                    tokio::select! {
                        result = &mut work => result,
                        () = sleep(inner.deadline) => {
                            timed_out.store(true, Ordering::Release);
                            cancel.cancel();
                            activity.progress(Progress {
                                cancellable: Some(false),
                                ..Progress::default()
                            });
                            work.await
                        }
                    }
                }
            };
            let result = if creation {
                lanes.in_creation_lane(&ctx, &dir, true, run).await
            } else {
                lanes.in_lane(&ctx, &dir, true, run).await
            };
            match result {
                Ok(()) => {
                    activity.succeed();
                    true
                }
                Err(error) => {
                    if inner.closing.load(Ordering::Acquire) {
                        activity.interrupt();
                    } else if timed_out.load(Ordering::Acquire) {
                        let mut failure = safe_git_failure(&GitError::Other(String::new()));
                        failure.category = "timeout".to_owned();
                        failure.message = "Git operation exceeded its total deadline. Review repository state before retrying.";
                        activity.fail(&failure);
                    } else if cancel.is_cancelled() {
                        activity.cancelled();
                    } else {
                        activity.fail(&error.safe());
                    }
                    false
                }
            }
        }
        .boxed()
    }

    /// The entry point of client bulk requests. A bulk switch to base only ever
    /// touches primary checkouts: linked worktrees keep their branches even if a
    /// client sends them.
    pub async fn start_bulk_request(
        &self,
        mut params: GitOperationBulkStartParams,
    ) -> Result<GitOperationBulkStartResult, ServiceError> {
        if params.kind == GitOperationBulkStartParamsKind::SwitchBaseAndPull {
            let repos = unique(&params.repos);
            if !repos.is_empty() && repos.len() <= BULK_LIMIT {
                params.repos = self
                    .inner
                    .git
                    .primary_worktree_repos(&params.project_id, repos)
                    .await;
                if params.repos.is_empty() {
                    return Err(ServiceError::internal(
                        "Only primary worktrees can be switched to base",
                    ));
                }
            }
        }
        self.start_bulk(params).await
    }

    pub fn start_bulk(
        &self,
        params: GitOperationBulkStartParams,
    ) -> BoxFuture<'static, Result<GitOperationBulkStartResult, ServiceError>> {
        let this = self.clone();
        async move { this.run_bulk(params).await }.boxed()
    }

    async fn run_bulk(
        &self,
        params: GitOperationBulkStartParams,
    ) -> Result<GitOperationBulkStartResult, ServiceError> {
        self.admit()?;
        let repos = unique(&params.repos);
        if repos.is_empty() || repos.len() > BULK_LIMIT {
            return Err(ServiceError::internal(
                "Bulk Git operations are limited to 100 repositories",
            ));
        }
        let git = self.inner.git.clone();
        for repo in &repos {
            git.resolve_repo_dir(&params.project_id, repo).await?;
        }
        let kind = bulk_kind(params.kind);
        let id = new_id();
        let scope = ActivityScope {
            project_id: Some(params.project_id.clone()),
            project_name: Some(git.project_name(&params.project_id)?),
            ..ActivityScope::default()
        };
        let parent = self.inner.activities.start(
            ActivityStart {
                id: Some(id.clone()),
                kind: format!("git.{}.all", kind.name()),
                title: format!("{} all repositories", kind.label()),
                scope: Some(scope),
                ..ActivityStart::default()
            },
            Arc::new(Actions {
                inner: Arc::downgrade(&self.inner),
                id: id.clone(),
                retried: Retried::Bulk(params.clone()),
            }),
        )?;
        let cancel = CancellationToken::new();
        let (done, settled) = watch::channel(None);
        self.running().insert(
            id.clone(),
            Running {
                cancel: cancel.clone(),
                activity: parent.clone(),
                started: Arc::new(AtomicBool::new(true)),
                children: Some(Vec::new()),
                done: settled,
            },
        );
        let mut child_ids = Vec::new();
        let mut children = Vec::new();
        for repo in &repos {
            let operation = Operation {
                project_id: params.project_id.clone(),
                repo: repo.clone(),
                kind: kind.clone(),
            };
            match self.start_child(operation.clone(), Some(id.clone())).await {
                Ok(child) => {
                    let mut running = self.running();
                    // Absent when it already settled.
                    let done = running
                        .get(&child.operation_id)
                        .map(|entry| entry.done.clone());
                    if let Some(entry) = running.get_mut(&id)
                        && let Some(ids) = &mut entry.children
                    {
                        ids.push(child.operation_id.clone());
                    }
                    children.push((child.operation_id.clone(), done));
                    child_ids.push(child.operation_id);
                }
                Err(_) => {
                    let failed = self.inner.activities.start(
                        ActivityStart {
                            parent_id: Some(id.clone()),
                            kind: format!("git.{}", kind.name()),
                            title: operation.title(),
                            scope: Some(ActivityScope {
                                project_id: Some(params.project_id.clone()),
                                project_name: None,
                                repository_path: Some(repo.clone()),
                            }),
                            ..ActivityStart::default()
                        },
                        Arc::new(crate::activity::NoActions),
                    )?;
                    failed.fail(&safe_git_failure(&GitError::Other(String::new())));
                    child_ids.push(failed.id().to_owned());
                    children.push((failed.id().to_owned(), None));
                }
            }
        }
        let this = self.clone();
        let parent_id = id.clone();
        let total = repos.len();
        tokio::spawn(async move {
            let completed = AtomicUsize::new(0);
            let results = join_all(children.into_iter().map(|(_, done)| {
                let (completed, parent) = (&completed, &parent);
                async move {
                    let succeeded = match done {
                        Some(mut done) => done
                            .wait_for(Option::is_some)
                            .await
                            .is_ok_and(|value| *value == Some(true)),
                        None => false,
                    };
                    let completed = completed.fetch_add(1, Ordering::AcqRel) + 1;
                    parent.progress(Progress {
                        progress: Some(ActivityProgress {
                            completed: completed as f64,
                            total: total as f64,
                        }),
                        ..Progress::default()
                    });
                    succeeded
                }
            }))
            .await;
            this.running().remove(&parent_id);
            let succeeded = results.iter().all(|ok| *ok);
            if succeeded {
                parent.succeed();
            } else if this.closing() {
                parent.interrupt();
            } else if cancel.is_cancelled() {
                parent.cancelled();
            } else {
                let mut failure = safe_git_failure(&GitError::Other(String::new()));
                failure.category = "partial_failure".to_owned();
                failure.message = "Some repositories failed. Review the individual results.";
                parent.fail(&failure);
            }
            done.send_replace(Some(succeeded));
        });
        Ok(GitOperationBulkStartResult {
            operation_id: id,
            child_operation_ids: child_ids,
        })
    }

    pub fn cancel(&self, operation_id: &str) -> GitOperationCancelResult {
        let refused = GitOperationCancelResult {
            accepted: false,
            reason: Some(NOT_CANCELLABLE.to_owned()),
        };
        let running = self.running();
        let Some(entry) = running.get(operation_id) else {
            return refused;
        };
        if self.closing() || entry.cancel.is_cancelled() {
            return refused;
        }
        if !Self::stop(&running, entry) {
            return refused;
        }
        GitOperationCancelResult {
            accepted: true,
            reason: None,
        }
    }

    /// `false` for a bulk operation without a running child.
    fn stop(running: &HashMap<String, Running>, entry: &Running) -> bool {
        let Some(ids) = &entry.children else {
            entry.cancel.cancel();
            entry.stop_offering_cancel();
            return true;
        };
        let children: Vec<_> = ids.iter().filter_map(|id| running.get(id)).collect();
        if children.is_empty() {
            return false;
        }
        entry.cancel.cancel();
        entry.stop_offering_cancel();
        for child in children {
            child.cancel.cancel();
            child.stop_offering_cancel();
        }
        true
    }

    /// Cancels what runs and waits for it.
    pub async fn close(&self) {
        self.inner.closing.store(true, Ordering::Release);
        let settled: Vec<_> = {
            let running = self.running();
            for entry in running.values() {
                Self::stop(&running, entry);
            }
            running.values().map(|entry| entry.done.clone()).collect()
        };
        tokio::join!(
            self.inner.git.close_remote_caches(),
            join_all(settled.into_iter().map(|mut done| async move {
                let _ = done.wait_for(Option::is_some).await;
            })),
        );
    }
}

#[cfg(test)]
#[path = "tests/operations.rs"]
mod tests;
