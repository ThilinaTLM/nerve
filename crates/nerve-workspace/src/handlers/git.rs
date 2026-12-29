//! `git.*` and `github.*`.

use nerve_compat::json::WholeNumber as _;
use nerve_contracts::operations::*;
use nerve_contracts::{ApiError, GitMutationResponse};
use nerve_git::lanes::GitCtx;
use nerve_protocol::ports::{Ctx, OperationRegistry, Register, RegisterError};
use serde_json::{Value, json};

use super::{failed, shaped};
use crate::ServiceError;
use crate::git::issue_sync::IssueSync;
use crate::git::operations::{GitOperations, Operation, OperationKind};
use crate::git::pr_sync::PrSyncService;
use crate::git::reporting::{Mutation, MutationReporting};
use crate::git::sync::GitWorkspaceSync;
use crate::git::{Error, GitService};

#[derive(Clone)]
pub struct GitHandlers {
    pub git: GitService,
    pub reporting: MutationReporting,
    pub operations: GitOperations,
    pub sync: GitWorkspaceSync,
    pub pr_sync: PrSyncService,
    pub issue_sync: IssueSync,
}

fn git_ctx(ctx: &Ctx) -> GitCtx {
    GitCtx::new(ctx.cancel.child_token())
}

fn read<T>(result: Result<T, Error>) -> Result<T, ApiError> {
    result.map_err(|error| failed(error.into_service()))
}

/// Who holds a watch; released when the connection closes.
fn owner(ctx: &Ctx) -> Result<&str, ApiError> {
    ctx.monitor_owner
        .as_deref()
        .ok_or_else(|| ApiError::internal("Git monitoring requires a live protocol session"))
}

fn repo(repo: &str) -> &str {
    if repo.is_empty() { "." } else { repo }
}

/// The operation a start request asks for.
fn operation(params: impl serde::Serialize) -> Result<Operation, ApiError> {
    let request: Value = shaped(params)?;
    let text = |key: &str| request[key].as_str().map(str::to_owned);
    let kind = match text("kind").as_deref() {
        Some("fetch") => OperationKind::Fetch,
        Some("pull") => OperationKind::Pull,
        Some("push") => OperationKind::Push,
        Some("sync") => OperationKind::Sync,
        Some("switchBaseAndPull") => OperationKind::SwitchBaseAndPull {
            base_branch: text("baseBranch"),
        },
        Some("checkout") => OperationKind::Checkout {
            number: request["number"].whole_u64().unwrap_or_default(),
        },
        Some("clone") => OperationKind::Clone {
            remote_url: text("remoteUrl").unwrap_or_default(),
        },
        _ => return Err(ApiError::internal("Unknown Git operation")),
    };
    Ok(Operation {
        project_id: text("projectId").unwrap_or_default(),
        repo: text("repo").unwrap_or_else(|| ".".to_owned()),
        kind,
    })
}

impl GitHandlers {
    /// Runs and reports a mutation of one repository.
    async fn mutate(
        &self,
        ctx: &GitCtx,
        mutation: Mutation,
        project_id: &str,
        repo: &str,
        result: Result<GitMutationResponse, Error>,
    ) -> Result<GitMutationResponse, ApiError> {
        self.reporting
            .finish(ctx, mutation, project_id, repo, None, result)
            .await
            .map_err(|failure| failed(ServiceError::from(failure)))
    }

    /// With the revision of the workspace read that includes the effect.
    async fn revised(&self, response: GitMutationResponse, project_id: &str, repo: &str) -> Value {
        json!({
            "repo": response.repo,
            "workspaceRevision": self.sync.mutated(project_id, repo).await,
        })
    }

    /// Like [`Self::revised`], when repositories were added or removed.
    async fn rediscovered(&self, response: GitMutationResponse, project_id: &str) -> Value {
        json!({
            "repo": response.repo,
            "workspaceRevision": self.sync.rediscovered(project_id).await,
        })
    }

    pub fn register(&self, registry: &mut dyn OperationRegistry) -> Result<(), RegisterError> {
        macro_rules! on {
            ($operation:ty, |$held:ident, $ctx:ident, $params:ident| $body:expr) => {{
                let services = self.clone();
                registry.handle::<$operation, _, _>(move |$ctx, $params| {
                    let $held = services.clone();
                    async move {
                        let _ = &$ctx;
                        shaped($body)
                    }
                })?;
            }};
        }
        // A repository mutation: run, report, then await the read that shows it.
        macro_rules! mutation {
            ($operation:ty, $mutation:ident, $method:ident($($argument:ident),*)) => {
                on!($operation, |s, ctx, p| {
                    let (git, repo) = (git_ctx(&ctx), repo(&p.repo));
                    let result = s
                        .git
                        .$method(&git, &p.project_id, repo, $(&p.$argument),*)
                        .await;
                    let response = s
                        .mutate(&git, Mutation::$mutation, &p.project_id, repo, result)
                        .await?;
                    s.revised(response, &p.project_id, repo).await
                });
            };
        }
        macro_rules! pr_read {
            ($operation:ty, $method:ident) => {
                on!($operation, |s, ctx, p| {
                    let git = git_ctx(&ctx);
                    let found = s.git.$method(&git, &p.project_id, repo(&p.repo), p.number);
                    read(found.await)?
                });
            };
        }

        on!(GitOperationCancel, |s, ctx, p| {
            s.operations.cancel(&p.operation_id)
        });
        on!(GitOperationStart, |s, ctx, p| {
            s.operations.start(operation(p)?).await.map_err(failed)?
        });
        on!(GitOperationBulkStart, |s, ctx, p| {
            s.operations.start_bulk_request(p).await.map_err(failed)?
        });

        on!(GitWorkspaceWatchSync, |s, ctx, p| {
            read(s.sync.sync(owner(&ctx)?, p).await)?
        });
        on!(GitWorkspaceWatchClear, |s, ctx, p| {
            s.sync.clear(owner(&ctx)?, &p.project_id).await
        });
        on!(GitWorkspaceSnapshotGet, |s, ctx, p| {
            read(s.sync.snapshot(&p.project_id).await)?
        });
        on!(GitRepoDetailGet, |s, ctx, p| {
            read(s.sync.detail(&p.project_id, repo(&p.repo)).await)?
        });
        on!(GitWorkspaceRefresh, |s, ctx, p| {
            let found = s.sync.refresh(&p.project_id, p.repo.as_deref(), p.force);
            read(found.await)?
        });
        on!(GitProjectFilesStatusGet, |s, ctx, p| {
            read(s.git.project_file_status(&p.project_id, p.refresh).await)?
        });
        on!(GitBranchesList, |s, ctx, p| {
            let git = git_ctx(&ctx);
            read(
                s.git
                    .list_branches(&git, &p.project_id, repo(&p.repo))
                    .await,
            )?
        });
        on!(GitFileDiffGet, |s, ctx, p| {
            let git = git_ctx(&ctx);
            let found = s
                .git
                .file_diff(&git, &p.project_id, repo(&p.repo), &p.path, p.area);
            read(found.await)?
        });

        mutation!(GitBranchCreate, CreateBranch, create_branch(name));
        mutation!(GitBranchSwitch, SwitchBranch, switch_branch(name));
        mutation!(GitBranchDelete, DeleteBranch, delete_branch(name));
        mutation!(GitFileStage, StageFile, stage_file(path));
        mutation!(GitFileUnstage, UnstageFile, unstage_file(path));
        mutation!(GitFileDiscard, DiscardFile, discard_file(path));
        on!(GitStashCreate, |s, ctx, p| {
            let (git, repo) = (git_ctx(&ctx), repo(&p.repo));
            let paths = p.paths.unwrap_or_default();
            let result = s
                .git
                .create_stash(&git, &p.project_id, repo, p.area, &paths)
                .await;
            let response = s
                .mutate(&git, Mutation::CreateStash, &p.project_id, repo, result)
                .await?;
            s.revised(response, &p.project_id, repo).await
        });
        on!(GitStashApply, |s, ctx, p| {
            let (git, repo) = (git_ctx(&ctx), repo(&p.repo));
            let result = s
                .git
                .apply_stash(&git, &p.project_id, repo, p.index, &p.expected_hash)
                .await;
            let response = s
                .mutate(&git, Mutation::ApplyStash, &p.project_id, repo, result)
                .await?;
            s.revised(response, &p.project_id, repo).await
        });
        on!(GitStashDrop, |s, ctx, p| {
            let (git, repo) = (git_ctx(&ctx), repo(&p.repo));
            let result = s
                .git
                .drop_stash(&git, &p.project_id, repo, p.index, &p.expected_hash)
                .await;
            let response = s
                .mutate(&git, Mutation::DropStash, &p.project_id, repo, result)
                .await?;
            s.revised(response, &p.project_id, repo).await
        });
        on!(GitWorktreeCreate, |s, ctx, p| {
            let (git, repo) = (git_ctx(&ctx), repo(&p.repo));
            let result = s
                .git
                .create_worktree(&git, &p.project_id, repo, &p.branch, p.id.as_deref())
                .await;
            let response = s
                .mutate(&git, Mutation::CreateWorktree, &p.project_id, repo, result)
                .await?;
            s.rediscovered(response, &p.project_id).await
        });
        on!(GitWorktreeRemove, |s, ctx, p| {
            let (git, repo) = (git_ctx(&ctx), repo(&p.repo));
            let result = s
                .git
                .remove_worktree(&git, &p.project_id, repo, p.force, p.delete_branch)
                .await;
            let response = s
                .mutate(&git, Mutation::RemoveWorktree, &p.project_id, repo, result)
                .await?;
            s.rediscovered(response, &p.project_id).await
        });

        on!(GithubStatusGet, |s, ctx, p| {
            let git = git_ctx(&ctx);
            read(
                s.git
                    .github_status(&git, &p.project_id, repo(&p.repo))
                    .await,
            )?
        });
        on!(GithubIssueSnapshotGet, |s, ctx, p| {
            s.issue_sync.snapshot(&p.project_id, &p.repo)
        });
        on!(GithubIssueWatchSync, |s, ctx, p| {
            json!({ "revision": s.issue_sync.watch(owner(&ctx)?, &p.project_id, &p.repo) })
        });
        on!(GithubIssueWatchClear, |s, ctx, p| {
            json!({ "revision": s.issue_sync.clear(owner(&ctx)?, &p.project_id, &p.repo) })
        });
        on!(GithubIssueRefresh, |s, ctx, p| {
            s.issue_sync.refresh(&p.project_id, &p.repo).await
        });
        on!(GithubIssueSearch, |s, ctx, p| {
            let git = git_ctx(&ctx);
            let found = s.git.search_issues(&git, &p.project_id, &p.repo, &p.text);
            json!({ "issues": read(found.await)? })
        });
        on!(GithubIssueGet, |s, ctx, p| {
            let git = git_ctx(&ctx);
            let found = s.git.issue(&git, &p.project_id, repo(&p.repo), p.number);
            read(found.await)?
        });
        on!(GithubPrList, |s, ctx, p| {
            let git = git_ctx(&ctx);
            let found = s
                .git
                .list_open_prs(&git, &p.project_id, repo(&p.repo), &p.filters);
            read(found.await)?
        });
        on!(GithubPrCachedList, |s, ctx, p| {
            let found = s
                .pr_sync
                .cached_open_prs(&p.project_id, repo(&p.repo), p.refresh);
            json!({
                "result": { "prs": found.snapshot.prs },
                "status": found.status,
                "refreshing": found.refreshing,
                "updatedAt": found.snapshot.updated_at,
            })
        });
        pr_read!(GithubPrInitialGet, pr_initial);
        pr_read!(GithubPrCoreGet, pr_core);
        pr_read!(GithubPrConversationGet, pr_conversation);
        pr_read!(GithubPrOverviewGet, pr_overview);
        pr_read!(GithubPrCommitsGet, pr_commits);
        pr_read!(GithubPrChecksGet, pr_checks);
        pr_read!(GithubPrFilesGet, pr_files);
        on!(GithubPrFileDiffGet, |s, ctx, p| {
            read(s.git.pr_file_diff(&git_ctx(&ctx), &p).await)?
        });
        on!(GithubPrMerge, |s, ctx, p| {
            let (git, repo) = (git_ctx(&ctx), repo(&p.repo));
            let result = s
                .git
                .merge_pr(
                    &git,
                    &p.project_id,
                    repo,
                    p.number,
                    p.method,
                    &p.expected_head_oid,
                )
                .await;
            let number = Some(p.number);
            s.reporting
                .finish(&git, Mutation::MergePr, &p.project_id, repo, number, result)
                .await
                .map_err(|failure| failed(failure.into()))?
        });

        on!(GithubPrSnapshotGet, |s, ctx, p| {
            s.pr_sync.snapshot(&p.project_id, &p.repo)
        });
        on!(GithubPrWatchSync, |s, ctx, p| {
            json!({ "revision": s.pr_sync.sync(owner(&ctx)?, p) })
        });
        on!(GithubPrWatchClear, |s, ctx, p| {
            json!({ "revision": s.pr_sync.clear(owner(&ctx)?, &p.project_id, &p.repo) })
        });
        on!(GithubPrRefresh, |s, ctx, p| {
            let number = p.number.and_then(|number| i64::try_from(number).ok());
            s.pr_sync.refresh(&p.project_id, &p.repo, number).await
        });
        on!(GithubPrExpect, |s, ctx, p| {
            s.pr_sync.expect(&p.project_id, &p.repo, &p.branch);
            json!({ "accepted": true })
        });
        Ok(())
    }
}
