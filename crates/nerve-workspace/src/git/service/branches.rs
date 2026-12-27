//! Branch and working tree mutations.

use std::path::Path;

use nerve_contracts::{GitBranchSummary, GitBranchesListResult, GitMutationResponse};
use nerve_git::lanes::GitCtx;

use super::{Error, GitService, map_git};
use crate::git::{parse_porcelain_v2, refs};

pub(super) fn invalid_branch_name(name: &str, git: &str) -> Error {
    Error::workflow(
        400,
        "GIT_INVALID_BRANCH_NAME",
        format!("'{name}' is not a valid {git} branch name."),
    )
}

impl GitService {
    pub async fn list_branches(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
    ) -> Result<GitBranchesListResult, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        let metadata = self.reads().metadata(ctx, &dir, Default::default()).await?;
        Ok(GitBranchesListResult {
            branches: refs::branches(&metadata),
        })
    }

    async fn find_branch(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        name: &str,
    ) -> Result<GitBranchSummary, Error> {
        self.list_branches(ctx, project_id, relative_path)
            .await?
            .branches
            .into_iter()
            .find(|branch| branch.name == name)
            .ok_or_else(|| {
                Error::workflow(
                    404,
                    "GIT_BRANCH_NOT_FOUND",
                    format!("Branch '{name}' was not found."),
                )
            })
    }

    pub async fn create_branch(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        name: &str,
    ) -> Result<GitMutationResponse, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        self.lanes()
            .in_lane(ctx, &dir, false, async |ctx| {
                let dir = self.resolve_repo_dir(project_id, relative_path).await?;
                if !self.reads().validate_branch_name(&ctx, name).await? {
                    return Err(invalid_branch_name(name, "git"));
                }
                map_git(self.run_git(&ctx, &dir, &["switch", "-c", name]).await)?;
                self.invalidate_stable_metadata(&dir);
                self.mutated(&ctx, project_id, relative_path, &dir).await
            })
            .await
    }

    pub async fn switch_branch(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        name: &str,
    ) -> Result<GitMutationResponse, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        self.lanes()
            .in_lane(ctx, &dir, false, async |ctx| {
                let dir = self.resolve_repo_dir(project_id, relative_path).await?;
                let target = self
                    .find_branch(&ctx, project_id, relative_path, name)
                    .await?;
                let args: &[&str] = if target.remote {
                    &["switch", "--track", name]
                } else {
                    &["switch", name]
                };
                map_git(self.run_git(&ctx, &dir, args).await)?;
                self.invalidate_stable_metadata(&dir);
                self.mutated(&ctx, project_id, relative_path, &dir).await
            })
            .await
    }

    pub async fn delete_branch(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        name: &str,
    ) -> Result<GitMutationResponse, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        self.lanes()
            .in_lane(ctx, &dir, false, async |ctx| {
                let dir = self.resolve_repo_dir(project_id, relative_path).await?;
                let target = self
                    .find_branch(&ctx, project_id, relative_path, name)
                    .await?;
                if target.remote {
                    return Err(Error::workflow(
                        400,
                        "GIT_REMOTE_BRANCH_DELETE_UNSUPPORTED",
                        "Only local branches can be deleted.",
                    ));
                }
                if target.current {
                    return Err(Error::workflow(
                        409,
                        "GIT_CURRENT_BRANCH_DELETE",
                        "Switch to another branch before deleting the current branch.",
                    ));
                }
                let base = self.detect_base_branch(&ctx, &dir).await?;
                if name == base {
                    return Err(Error::workflow(
                        409,
                        "GIT_BASE_BRANCH_DELETE",
                        format!("The base branch '{base}' cannot be deleted."),
                    ));
                }
                let args = ["branch", "--delete", "--", name];
                map_git(self.run_git(&ctx, &dir, &args).await)?;
                self.invalidate_stable_metadata(&dir);
                self.mutated(&ctx, project_id, relative_path, &dir).await
            })
            .await
    }

    /// From a fresh metadata read; an unreadable repository gives `main`.
    pub async fn detect_base_branch(&self, ctx: &GitCtx, repo_dir: &Path) -> Result<String, Error> {
        match self
            .reads()
            .metadata(ctx, repo_dir, Default::default())
            .await
        {
            Ok(metadata) => {
                let head = metadata.branch.head.as_deref();
                Ok(refs::RefSnapshot::new(&metadata.refs, head).base_branch())
            }
            Err(error) => {
                let error = Error::from(error);
                if error.is_cancelled() {
                    Err(error)
                } else {
                    Ok("main".to_string())
                }
            }
        }
    }

    pub async fn stage_file(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        path: &str,
    ) -> Result<GitMutationResponse, Error> {
        let args = ["add", "--", path];
        self.file_mutation(ctx, project_id, relative_path, &args)
            .await
    }

    pub async fn unstage_file(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        path: &str,
    ) -> Result<GitMutationResponse, Error> {
        let args = ["restore", "--staged", "--", path];
        self.file_mutation(ctx, project_id, relative_path, &args)
            .await
    }

    async fn file_mutation(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        args: &[&str],
    ) -> Result<GitMutationResponse, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        self.lanes()
            .in_lane(ctx, &dir, false, async |ctx| {
                let dir = self.resolve_repo_dir(project_id, relative_path).await?;
                map_git(self.run_git(&ctx, &dir, args).await)?;
                self.mutated(&ctx, project_id, relative_path, &dir).await
            })
            .await
    }

    /// Back to HEAD: unstaged, restored, and removed if it is new.
    pub async fn discard_file(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        path: &str,
    ) -> Result<GitMutationResponse, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        self.lanes()
            .in_lane(ctx, &dir, false, async |ctx| {
                let dir = self.resolve_repo_dir(project_id, relative_path).await?;
                let args = ["status", "--porcelain=v2"];
                let status = self.run_git(&ctx, &dir, &args).await?;
                let untracked = parse_porcelain_v2(&status.stdout)
                    .iter()
                    .find(|file| file.path == path || file.renamed_from.as_deref() == Some(path))
                    .is_some_and(|file| file.untracked);
                // Each step may not apply to the path; `clean` settles it.
                let args = ["restore", "--staged", "--", path];
                let _ = self.run_git(&ctx, &dir, &args).await;
                if !untracked {
                    let args = ["restore", "--worktree", "--", path];
                    let _ = self.run_git(&ctx, &dir, &args).await;
                }
                map_git(self.run_git(&ctx, &dir, &["clean", "-f", "--", path]).await)?;
                self.mutated(&ctx, project_id, relative_path, &dir).await
            })
            .await
    }
}
