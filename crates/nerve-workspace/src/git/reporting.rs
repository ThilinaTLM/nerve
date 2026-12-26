//! What every mutation of the git service goes through: failed ones are reported
//! to Activity with fixed text; successful ones invalidate shared reads and tell
//! the workspace store.

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use nerve_contracts::{
    ActivityScope, GitMutationResponse, GithubPrCheckoutResponse, GithubPrMergeResult,
};
use nerve_git::lanes::{GitCtx, GitLanes};

use super::activity::GitActivities;
use super::operations::{Operation, OperationKind, OperationRepositories};
use super::{Error, GitService};
use crate::ServiceError;
use crate::activity::{ActivityStart, NoActions};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mutation {
    CreateBranch,
    SwitchBranch,
    DeleteBranch,
    CreateWorktree,
    RemoveWorktree,
    StageFile,
    UnstageFile,
    DiscardFile,
    SyncBranch,
    SwitchBaseAndPull,
    Push,
    Pull,
    Fetch,
    CreateStash,
    ApplyStash,
    DropStash,
    CheckoutPr,
    Clone,
    MergePr,
}

impl Mutation {
    /// The name in activity kinds.
    pub fn name(self) -> &'static str {
        match self {
            Self::CreateBranch => "createBranch",
            Self::SwitchBranch => "switchBranch",
            Self::DeleteBranch => "deleteBranch",
            Self::CreateWorktree => "createWorktree",
            Self::RemoveWorktree => "removeWorktree",
            Self::StageFile => "stageFile",
            Self::UnstageFile => "unstageFile",
            Self::DiscardFile => "discardFile",
            Self::SyncBranch => "syncBranch",
            Self::SwitchBaseAndPull => "switchBaseAndPull",
            Self::Push => "push",
            Self::Pull => "pull",
            Self::Fetch => "fetch",
            Self::CreateStash => "createStash",
            Self::ApplyStash => "applyStash",
            Self::DropStash => "dropStash",
            Self::CheckoutPr => "checkoutPr",
            Self::Clone => "clone",
            Self::MergePr => "mergePr",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::CreateBranch => "Create branch",
            Self::SwitchBranch => "Switch branch",
            Self::DeleteBranch => "Delete branch",
            Self::CreateWorktree => "Create worktree",
            Self::RemoveWorktree => "Remove worktree",
            Self::StageFile => "Stage file",
            Self::UnstageFile => "Unstage file",
            Self::DiscardFile => "Discard changes",
            Self::SyncBranch => "Sync branch",
            Self::SwitchBaseAndPull => "Switch to base and pull",
            Self::Push => "Push",
            Self::Pull => "Pull",
            Self::Fetch => "Fetch",
            Self::CreateStash => "Create stash",
            Self::ApplyStash => "Apply stash",
            Self::DropStash => "Drop stash",
            Self::CheckoutPr => "Check out pull request",
            Self::Clone => "Clone repository",
            Self::MergePr => "Merge pull request",
        }
    }

    /// These change the set of repositories.
    pub fn is_project_wide(self) -> bool {
        matches!(
            self,
            Self::Clone | Self::CreateWorktree | Self::RemoveWorktree
        )
    }
}

/// A mutation that succeeded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MutationSignal {
    pub mutation: Mutation,
    pub project_id: String,
    pub repo: String,
    /// The branch of the repository afterwards.
    pub branch: Option<String>,
    /// The pull request, when the mutation names one.
    pub number: Option<u64>,
}

pub type MutationListener = Arc<dyn Fn(MutationSignal) + Send + Sync>;

/// What a mutation answers with.
pub trait Mutated {
    fn current_branch(&self) -> Option<&str>;
}

impl Mutated for GitMutationResponse {
    fn current_branch(&self) -> Option<&str> {
        self.repo.current_branch.as_deref()
    }
}

#[async_trait]
pub trait ReadInvalidation: Send + Sync {
    fn project(&self, project_id: &str);
    async fn repository(&self, project_id: &str, repo: &str);
}

#[async_trait]
impl ReadInvalidation for GitService {
    fn project(&self, project_id: &str) {
        self.invalidate_project_reads(project_id, false);
    }
    async fn repository(&self, project_id: &str, repo: &str) {
        self.invalidate_repo_reads(project_id, repo, false).await;
    }
}

/// A failed mutation and the activity that reports it.
#[derive(Debug)]
pub struct MutationFailure {
    pub error: Error,
    pub activity_id: Option<String>,
}

impl From<MutationFailure> for ServiceError {
    fn from(failure: MutationFailure) -> Self {
        let error = failure.error.into_service();
        match failure.activity_id {
            Some(id) => {
                let mut details = error
                    .details
                    .as_deref()
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!({}));
                details["activityId"] = id.into();
                error.with_details(details)
            }
            None => error,
        }
    }
}

#[derive(Clone)]
pub struct MutationReporting {
    invalidation: Arc<dyn ReadInvalidation>,
    activities: Arc<dyn GitActivities>,
    listener: MutationListener,
}

impl MutationReporting {
    pub fn new(
        invalidation: Arc<dyn ReadInvalidation>,
        activities: Arc<dyn GitActivities>,
        listener: MutationListener,
    ) -> Self {
        Self {
            invalidation,
            activities,
            listener,
        }
    }

    /// Reports the outcome of a mutation. A tracked operation (`ctx.activity_id`)
    /// already owns the activity.
    pub async fn finish<R: Mutated>(
        &self,
        ctx: &GitCtx,
        mutation: Mutation,
        project_id: &str,
        repo: &str,
        number: Option<u64>,
        result: Result<R, Error>,
    ) -> Result<R, MutationFailure> {
        let response = match result {
            Ok(response) => response,
            Err(error) => {
                let activity_id = ctx
                    .activity_id
                    .is_none()
                    .then(|| self.report(mutation, project_id, repo, &error))
                    .flatten();
                return Err(MutationFailure { error, activity_id });
            }
        };
        if mutation.is_project_wide() {
            self.invalidation.project(project_id);
        } else {
            self.invalidation.repository(project_id, repo).await;
        }
        (self.listener)(MutationSignal {
            mutation,
            project_id: project_id.to_owned(),
            repo: repo.to_owned(),
            branch: response.current_branch().map(str::to_owned),
            number,
        });
        Ok(response)
    }

    /// A reporting failure never replaces the mutation's error.
    fn report(
        &self,
        mutation: Mutation,
        project_id: &str,
        repo: &str,
        error: &Error,
    ) -> Option<String> {
        let activity = self
            .activities
            .start(
                ActivityStart {
                    kind: format!("git.{}", mutation.name()),
                    title: format!("{} failed", mutation.label()),
                    scope: Some(ActivityScope {
                        project_id: Some(project_id.to_owned()),
                        project_name: None,
                        repository_path: Some(repo.to_owned()),
                    }),
                    ..ActivityStart::default()
                },
                Arc::new(NoActions),
            )
            .ok()?;
        activity.fail(&error.safe());
        Some(activity.id().to_owned())
    }
}

impl Mutated for GithubPrCheckoutResponse {
    fn current_branch(&self) -> Option<&str> {
        self.repo.current_branch.as_deref()
    }
}

impl Mutated for GithubPrMergeResult {
    fn current_branch(&self) -> Option<&str> {
        None
    }
}

/// The git service as tracked operations see it: every mutation reported.
#[derive(Clone)]
pub struct ReportedRepositories {
    git: GitService,
    reporting: MutationReporting,
}

impl ReportedRepositories {
    pub fn new(git: GitService, reporting: MutationReporting) -> Self {
        Self { git, reporting }
    }
}

#[async_trait]
impl OperationRepositories for ReportedRepositories {
    fn lanes(&self) -> &GitLanes {
        self.git.lanes()
    }

    fn project_name(&self, project_id: &str) -> Result<String, Error> {
        Ok(self.git.project(project_id)?.name)
    }

    async fn resolve_repo_dir(&self, project_id: &str, repo: &str) -> Result<PathBuf, Error> {
        self.git.resolve_repo_dir(project_id, repo).await
    }

    async fn primary_worktree_repos(&self, project_id: &str, repos: Vec<String>) -> Vec<String> {
        self.git.primary_worktree_repos(project_id, repos).await
    }

    async fn run(&self, ctx: &GitCtx, operation: &Operation) -> Result<(), Error> {
        let (git, id, repo) = (&self.git, &*operation.project_id, &*operation.repo);
        macro_rules! report {
            ($mutation:ident, $number:expr, $call:expr) => {{
                let result = $call.await;
                self.reporting
                    .finish(ctx, Mutation::$mutation, id, repo, $number, result)
                    .await
                    .map(drop)
                    .map_err(|failure| failure.error)
            }};
        }
        match &operation.kind {
            OperationKind::Fetch => report!(Fetch, None, git.fetch(ctx, id, repo)),
            OperationKind::Pull => report!(Pull, None, git.pull(ctx, id, repo)),
            OperationKind::Push => report!(Push, None, git.push(ctx, id, repo)),
            OperationKind::Sync => report!(SyncBranch, None, git.sync_branch(ctx, id, repo)),
            OperationKind::SwitchBaseAndPull { base_branch } => report!(
                SwitchBaseAndPull,
                None,
                git.switch_base_and_pull(ctx, id, repo, base_branch.as_deref())
            ),
            OperationKind::Checkout { number } => report!(
                CheckoutPr,
                Some(*number),
                git.checkout_pr(ctx, id, repo, *number)
            ),
            OperationKind::Clone { remote_url } => {
                report!(Clone, None, git.clone_repository(ctx, id, repo, remote_url))
            }
        }
    }

    async fn close_remote_caches(&self) {
        self.git.close().await;
    }
}

#[cfg(test)]
#[path = "tests/reporting.rs"]
mod tests;
