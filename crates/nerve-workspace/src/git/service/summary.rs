//! Repository summaries and the overview of one repository.

use std::path::Path;
use std::sync::Arc;

use nerve_contracts::{GitFileChange, GitOverviewResponse, GitRepoSummary, lit};
use nerve_git::lanes::GitCtx;

use super::{Error, GitService};
use crate::git::metadata_cache::stable_metadata;
use crate::git::paths;
use crate::git::read::{BranchState, Metadata, Snapshot};

/// What a summary is made of: a status read, and the metadata when it was read
/// along.
pub(super) struct SummaryRead<'a> {
    pub branch: &'a BranchState,
    pub files: &'a [GitFileChange],
    pub metadata: Option<&'a Metadata>,
}

impl<'a> From<&'a Snapshot> for SummaryRead<'a> {
    fn from(snapshot: &'a Snapshot) -> Self {
        Self {
            branch: &snapshot.metadata.branch,
            files: &snapshot.files,
            metadata: Some(&snapshot.metadata),
        }
    }
}

/// The folder that holds the shared git directory (`<repo>/.git` -> `<repo>`).
pub(super) fn repository_name(common_dir: &Path) -> String {
    let name = |path: Option<&Path>| {
        path.and_then(Path::file_name)
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    };
    let leaf = name(Some(common_dir));
    if leaf == ".git" {
        return name(common_dir.parent());
    }
    match leaf.strip_suffix(".git") {
        Some(stem) if !stem.is_empty() => stem.to_string(),
        _ => leaf,
    }
}

impl GitService {
    pub(super) async fn summarize_repo(
        &self,
        ctx: &GitCtx,
        repo_dir: &Path,
        relative_path: &str,
        name: &str,
        read: Option<SummaryRead<'_>>,
    ) -> Result<GitRepoSummary, Error> {
        let snapshot;
        let read = match read {
            Some(read) => read,
            None => {
                snapshot = self.reads().snapshot(ctx, repo_dir, false).await?;
                SummaryRead::from(&snapshot)
            }
        };
        let stable = match read.metadata {
            Some(metadata) => {
                let mut metadata = metadata.clone();
                metadata.branch = read.branch.clone();
                Arc::new(stable_metadata(&metadata))
            }
            None => self.stable_metadata(ctx, repo_dir).await?,
        };
        let SummaryRead { branch, files, .. } = read;
        let on_base_branch = branch.head.as_deref() == Some(&stable.base_branch);
        let has_remote = stable.remote_state.has_remote;
        let unpublished_count =
            if has_remote && !branch.detached && branch.head.is_some() && branch.upstream.is_none()
            {
                self.unpublished_count(ctx, repo_dir).await?
            } else {
                None
            };
        let identity = self.identity(repo_dir).await?;
        let primary_worktree = paths::same(&identity.git_dir, &identity.common_dir);
        let merged_to_base = !branch.detached
            && !on_base_branch
            && branch.head.is_some()
            && self
                .merged_to_base_ref(ctx, repo_dir, &stable.comparison_base_ref)
                .await;
        let tracked = |count: Option<u32>| {
            branch
                .upstream
                .as_ref()
                .map(|_| i64::from(count.unwrap_or(0)))
        };
        Ok(GitRepoSummary {
            relative_path: relative_path.to_string(),
            abs_dir: repo_dir.to_string_lossy().into_owned(),
            name: if primary_worktree {
                name.to_string()
            } else {
                repository_name(&identity.common_dir)
            },
            worktree_group: paths::key(&identity.common_dir).unwrap_or_default(),
            primary_worktree,
            is_repo: lit::True,
            current_branch: branch.head.clone(),
            detached: branch.detached,
            ahead: tracked(branch.ahead),
            behind: tracked(branch.behind),
            has_upstream: branch.upstream.is_some(),
            unpublished_count,
            stash_count: stable.stash_count,
            has_remote,
            has_github_remote: stable.remote_state.github_repository.is_some(),
            base_branch: stable.base_branch.clone(),
            on_base_branch,
            merged_to_base,
            dirty: !files.is_empty(),
            change_count: files.len() as u64,
        })
    }

    /// Commits a first push would upload; `None` when unknown.
    async fn unpublished_count(&self, ctx: &GitCtx, repo_dir: &Path) -> Result<Option<u64>, Error> {
        match self
            .reads()
            .count_unpublished(ctx, repo_dir, "origin")
            .await
        {
            Ok(count) => Ok(Some(u64::from(count))),
            Err(error) => {
                let error = Error::from(error);
                if error.is_cancelled() {
                    Err(error)
                } else {
                    Ok(None)
                }
            }
        }
    }

    /// A branch still at the base tip has no work of its own yet, so it is not
    /// "merged".
    async fn merged_to_base_ref(&self, ctx: &GitCtx, repo_dir: &Path, base: &str) -> bool {
        let reads = self.reads();
        if !reads
            .is_ancestor(ctx, repo_dir, "HEAD", base)
            .await
            .unwrap_or(false)
        {
            return false;
        }
        let head = reads.resolve_revision(ctx, repo_dir, "HEAD").await;
        let base = reads.resolve_revision(ctx, repo_dir, base).await;
        matches!((head, base), (Ok(head), Ok(base)) if head != base)
    }

    pub(super) async fn read_summary(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
    ) -> Result<GitRepoSummary, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        let status = self.reads().status_snapshot(ctx, &dir, false).await?;
        let name = self.repo_name(project_id, relative_path)?;
        let read = SummaryRead {
            branch: &status.branch,
            files: &status.files,
            metadata: None,
        };
        self.summarize_repo(ctx, &dir, relative_path, &name, Some(read))
            .await
    }

    pub(super) async fn build_overview(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
    ) -> Result<GitOverviewResponse, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        let snapshot = self.reads().snapshot(ctx, &dir, false).await?;
        let name = self.repo_name(project_id, relative_path)?;
        let read = SummaryRead::from(&snapshot);
        let repo = self
            .summarize_repo(ctx, &dir, relative_path, &name, Some(read))
            .await?;
        let files = snapshot.files;
        let count = |matches: fn(&GitFileChange) -> bool| {
            files.iter().filter(|file| matches(file)).count() as u64
        };
        Ok(GitOverviewResponse {
            stale: None,
            base_branch: repo.base_branch.clone(),
            on_base_branch: repo.on_base_branch,
            staged_count: count(|file| file.staged),
            unstaged_count: count(|file| !file.untracked && file.worktree != " "),
            untracked_count: count(|file| file.untracked),
            recent_commits: snapshot.metadata.recent_commits,
            stashes: snapshot.metadata.stashes,
            files,
            repo,
        })
    }
}
