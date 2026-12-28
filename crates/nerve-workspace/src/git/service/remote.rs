//! Workflows that reach a remote.

use std::path::Path;

use nerve_contracts::GitMutationResponse;
use nerve_git::cli::{CommandOptions, Program};
use nerve_git::lanes::GitCtx;

use super::branches::invalid_branch_name;
use super::{Error, GitService, map_git};

/// Never prompt: a background fetch has nobody to answer. Git asks the askpass
/// helper before the terminal, and an empty answer fails authentication.
pub const BACKGROUND_FETCH_ENV: &[(&str, &str)] = &[
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GCM_INTERACTIVE", "never"),
    #[cfg(not(windows))]
    ("SSH_ASKPASS_REQUIRE", "never"),
    #[cfg(not(windows))]
    ("GIT_ASKPASS", "true"),
    // Windows asks on a hidden console instead, so every askpass is one that
    // fails, also in place of a configured window.
    #[cfg(windows)]
    ("GIT_ASKPASS", "false"),
    #[cfg(windows)]
    ("SSH_ASKPASS", "false"),
    #[cfg(windows)]
    ("SSH_ASKPASS_REQUIRE", "force"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundFetch {
    /// A user's remote operation runs or waits.
    Busy,
    Done {
        /// Whether a remote-tracking ref changed.
        moved: bool,
    },
}

fn detached(message: &str) -> Error {
    Error::workflow(409, "GIT_DETACHED_HEAD", message)
}

fn no_remote() -> Error {
    Error::workflow(
        409,
        "GIT_NO_REMOTE",
        "This repository does not have a remote configured.",
    )
}

fn no_upstream(message: impl Into<String>) -> Error {
    Error::workflow(409, "GIT_NO_UPSTREAM", message)
}

impl GitService {
    async fn command(&self, ctx: &GitCtx, dir: &Path, args: &[&str]) -> Result<(), Error> {
        map_git(self.run_git(ctx, dir, args).await).map(drop)
    }

    pub async fn has_upstream(&self, ctx: &GitCtx, dir: &Path) -> bool {
        let args = ["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"];
        self.run_git(ctx, dir, &args).await.is_ok()
    }

    pub async fn sync_branch(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
    ) -> Result<GitMutationResponse, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        self.lanes()
            .in_lane(ctx, &dir, true, async |ctx| {
                let dir = self.resolve_repo_dir(project_id, relative_path).await?;
                let summary = || self.mutated(&ctx, project_id, relative_path, &dir);
                let repo = summary().await?.repo;
                let Some(branch) = repo.current_branch.filter(|_| !repo.detached) else {
                    return Err(detached(
                        "Cannot sync a detached HEAD. Check out a branch first.",
                    ));
                };
                if !repo.has_remote {
                    return Err(no_remote());
                }
                self.command(&ctx, &dir, &["fetch", "--prune"]).await?;
                self.invalidate_stable_metadata(&dir);
                let mut repo = summary().await?.repo;
                if !repo.has_upstream {
                    let args = ["push", "-u", "origin", branch.as_str()];
                    self.command(&ctx, &dir, &args).await?;
                    return summary().await;
                }
                if repo.behind.unwrap_or(0) > 0 {
                    self.command(&ctx, &dir, &["pull", "--ff-only"]).await?;
                    repo = summary().await?.repo;
                }
                if repo.ahead.unwrap_or(0) > 0 {
                    self.command(&ctx, &dir, &["push"]).await?;
                }
                summary().await
            })
            .await
    }

    pub async fn switch_base_and_pull(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        requested_base: Option<&str>,
    ) -> Result<GitMutationResponse, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        self.lanes()
            .in_lane(ctx, &dir, true, async |ctx| {
                let dir = self.resolve_repo_dir(project_id, relative_path).await?;
                let repo = self
                    .mutated(&ctx, project_id, relative_path, &dir)
                    .await?
                    .repo;
                if !repo.has_remote {
                    return Err(no_remote());
                }
                // Switching a linked worktree would move its work to the base.
                if !repo.primary_worktree {
                    return Err(Error::workflow(
                        409,
                        "GIT_LINKED_WORKTREE",
                        "Only the primary worktree can switch to the base branch. Remove this worktree instead.",
                    ));
                }
                if let Some(base) = requested_base.filter(|base| !base.is_empty())
                    && !self.reads().validate_branch_name(&ctx, base).await?
                {
                    return Err(invalid_branch_name(base, "Git"));
                }
                let stable = self.stable_metadata(&ctx, &dir).await?;
                let base = requested_base.unwrap_or(&stable.base_branch);
                let remote_ref = format!("refs/remotes/origin/{base}");
                if stable.refs.refs.contains(&format!("refs/heads/{base}")) {
                    self.command(&ctx, &dir, &["switch", base]).await?;
                } else {
                    if !stable.refs.refs.contains(&remote_ref)
                        && stable.refs.origin_head.as_deref() != Some(&remote_ref)
                    {
                        return Err(Error::workflow(
                            404,
                            "GIT_BRANCH_NOT_FOUND",
                            format!("Base branch '{base}' was not found locally or on origin."),
                        ));
                    }
                    let tracked = format!("origin/{base}");
                    let args = ["switch", "--track", tracked.as_str()];
                    self.command(&ctx, &dir, &args).await?;
                }
                if !self.has_upstream(&ctx, &dir).await {
                    return Err(no_upstream(format!(
                        "Base branch '{base}' has no upstream to pull from."
                    )));
                }
                self.command(&ctx, &dir, &["pull", "--ff-only"]).await?;
                self.invalidate_stable_metadata(&dir);
                self.mutated(&ctx, project_id, relative_path, &dir).await
            })
            .await
    }

    pub async fn push(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
    ) -> Result<GitMutationResponse, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        self.lanes()
            .in_lane(ctx, &dir, true, async |ctx| {
                let dir = self.resolve_repo_dir(project_id, relative_path).await?;
                let args = ["rev-parse", "--abbrev-ref", "HEAD"];
                let head = self.run_git(&ctx, &dir, &args).await?;
                let branch = nerve_compat::text::trim(&head.stdout);
                if branch.is_empty() || branch == "HEAD" {
                    return Err(detached(
                        "Cannot push from a detached HEAD. Check out a branch first.",
                    ));
                }
                if self.has_upstream(&ctx, &dir).await {
                    self.command(&ctx, &dir, &["push"]).await?;
                } else {
                    let args = ["push", "-u", "origin", branch];
                    self.command(&ctx, &dir, &args).await?;
                }
                self.invalidate_stable_metadata(&dir);
                self.mutated(&ctx, project_id, relative_path, &dir).await
            })
            .await
    }

    pub async fn pull(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
    ) -> Result<GitMutationResponse, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        self.lanes()
            .in_lane(ctx, &dir, true, async |ctx| {
                let dir = self.resolve_repo_dir(project_id, relative_path).await?;
                if !self.has_upstream(&ctx, &dir).await {
                    return Err(no_upstream("Current branch has no upstream to pull from."));
                }
                self.command(&ctx, &dir, &["pull", "--ff-only"]).await?;
                self.invalidate_stable_metadata(&dir);
                self.mutated(&ctx, project_id, relative_path, &dir).await
            })
            .await
    }

    pub async fn fetch(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
    ) -> Result<GitMutationResponse, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        self.lanes()
            .in_lane(ctx, &dir, true, async |ctx| {
                let dir = self.resolve_repo_dir(project_id, relative_path).await?;
                self.command(&ctx, &dir, &["fetch", "--prune"]).await?;
                self.invalidate_stable_metadata(&dir);
                self.mutated(&ctx, project_id, relative_path, &dir).await
            })
            .await
    }

    /// `git fetch --prune` that yields to the user's remote operations and never
    /// prompts.
    pub async fn background_fetch(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
    ) -> Result<BackgroundFetch, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        if self.lanes().has_network_work(&dir).await? {
            return Ok(BackgroundFetch::Busy);
        }
        self.lanes()
            .in_lane(ctx, &dir, true, async |ctx| {
                let refs = || {
                    let args = [
                        "for-each-ref",
                        "--format=%(objectname) %(refname)",
                        "refs/remotes",
                    ];
                    let (ctx, dir) = (&ctx, &dir);
                    async move { self.run_git(ctx, dir, &args).await }
                };
                let before = refs().await?.stdout;
                let options = CommandOptions {
                    env: BACKGROUND_FETCH_ENV
                        .iter()
                        .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
                        .collect(),
                    ..CommandOptions::default()
                };
                let args = ["fetch", "--prune", "--no-tags", "--quiet"];
                self.run(&ctx, Program::Git, &dir, &args, options).await?;
                let moved = refs().await?.stdout != before;
                if moved {
                    self.invalidate_stable_metadata(&dir);
                }
                Ok::<_, Error>(BackgroundFetch::Done { moved })
            })
            .await
    }

    pub async fn clone_repository(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        remote_url: &str,
    ) -> Result<GitMutationResponse, Error> {
        if nerve_compat::text::trim(remote_url).is_empty()
            || nerve_compat::utf16::len(remote_url) > 4096
            || remote_url.contains(['\0', '\r', '\n'])
        {
            return Err(Error::workflow(
                400,
                "GIT_INVALID_REMOTE",
                "Invalid clone remote.",
            ));
        }
        let destination = self.resolve_repo_dir(project_id, relative_path).await?;
        self.lanes()
            .in_creation_lane(ctx, &destination, true, async |ctx| {
                let parent = destination.parent().unwrap_or(&destination);
                let target = destination.to_string_lossy();
                let args = ["clone", "--", remote_url, &target];
                self.command(&ctx, parent, &args).await?;
                self.mutated(&ctx, project_id, relative_path, &destination)
                    .await
            })
            .await
    }
}
