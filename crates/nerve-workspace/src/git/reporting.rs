//! What every mutation of the git service goes through: failed ones are reported
//! to Activity with fixed text; successful ones invalidate shared reads and tell
//! the workspace store.

use std::sync::Arc;

use async_trait::async_trait;
use nerve_contracts::{ActivityScope, GitMutationResponse};
use nerve_git::lanes::GitCtx;

use super::activity::GitActivities;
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

#[cfg(test)]
#[path = "tests/reporting.rs"]
mod tests;
