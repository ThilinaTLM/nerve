//! What the workspace store reads from, watches with and tells.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use async_trait::async_trait;
use nerve_contracts::{
    GitDiscoveryResponse, GitOverviewResponse, GitProjectReadError, GitRepoSummary,
};
use nerve_git::lanes::GitCtx;

use crate::git::{Error, GitService};
use crate::monitoring::WorkspaceMonitor;

/// Most changed files whose size and modification time are sampled per read.
const SIGNATURE_FILES: usize = 200;

#[async_trait]
pub trait WorkspaceReads: Send + Sync + 'static {
    async fn discover_repos(
        &self,
        project_id: &str,
        refresh: bool,
    ) -> Result<GitDiscoveryResponse, Error>;
    /// The full read: summary, files and stashes.
    async fn overview(&self, project_id: &str, repo: &str) -> Result<GitOverviewResponse, Error>;
    /// The cheap read: no file list.
    async fn repo_summary(&self, project_id: &str, repo: &str) -> Result<GitRepoSummary, Error>;
    /// What a discovery would report, without status reads.
    async fn list_repository_paths(&self, project_id: &str) -> Result<Vec<String>, Error>;
    async fn resolve_repo_dir(&self, project_id: &str, repo: &str) -> Result<PathBuf, Error>;

    /// Size and modification time of the changed files: an edit of a modified
    /// file leaves the status list as it is, but must move the detail revision.
    async fn file_signature(&self, repository: &Path, paths: Vec<String>) -> String {
        let repository = repository.to_path_buf();
        tokio::task::spawn_blocking(move || stat_signature(&repository, &paths))
            .await
            .unwrap_or_default()
    }
}

pub(crate) fn stat_signature(repository: &Path, paths: &[String]) -> String {
    paths
        .iter()
        .take(SIGNATURE_FILES)
        .map(
            |path| match std::fs::symlink_metadata(repository.join(path)) {
                Ok(info) => {
                    let modified = info
                        .modified()
                        .ok()
                        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                        .map_or(0, |since| since.as_millis());
                    format!("{path}:{}:{modified}", info.len())
                }
                Err(_) => format!("{path}:-"),
            },
        )
        .collect::<Vec<_>>()
        .join("\n")
}

#[async_trait]
impl WorkspaceReads for GitService {
    async fn discover_repos(
        &self,
        project_id: &str,
        refresh: bool,
    ) -> Result<GitDiscoveryResponse, Error> {
        GitService::discover_repos(self, &GitCtx::default(), project_id, refresh).await
    }
    async fn overview(&self, project_id: &str, repo: &str) -> Result<GitOverviewResponse, Error> {
        GitService::overview(self, &GitCtx::default(), project_id, repo).await
    }
    async fn repo_summary(&self, project_id: &str, repo: &str) -> Result<GitRepoSummary, Error> {
        GitService::repo_summary(self, &GitCtx::default(), project_id, repo).await
    }
    async fn list_repository_paths(&self, project_id: &str) -> Result<Vec<String>, Error> {
        GitService::list_repository_paths(self, &GitCtx::default(), project_id).await
    }
    async fn resolve_repo_dir(&self, project_id: &str, repo: &str) -> Result<PathBuf, Error> {
        GitService::resolve_repo_dir(self, project_id, repo).await
    }
}

/// The change monitor's repository watches, per connection.
#[async_trait]
pub trait RepositoryWatches: Send + Sync + 'static {
    /// Replaces the owner's watches of the project; per watched repository
    /// whether the watch is degraded.
    async fn set_repositories(
        &self,
        owner: &str,
        project_id: &str,
        repositories: Vec<(String, PathBuf)>,
    ) -> Result<HashMap<String, bool>, Error>;
    async fn clear_repositories(&self, owner: &str, project_id: &str) -> Result<(), Error>;
}

#[async_trait]
impl RepositoryWatches for WorkspaceMonitor {
    async fn set_repositories(
        &self,
        owner: &str,
        project_id: &str,
        repositories: Vec<(String, PathBuf)>,
    ) -> Result<HashMap<String, bool>, Error> {
        Ok(WorkspaceMonitor::set_repositories(self, owner, project_id, repositories).await?)
    }
    async fn clear_repositories(&self, owner: &str, project_id: &str) -> Result<(), Error> {
        Ok(WorkspaceMonitor::clear_repositories(self, owner, project_id).await?)
    }
}

/// A worktree's branch moved; also its first read, with no `previous`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BranchChange {
    pub project_id: String,
    pub repo: String,
    pub branch: Option<String>,
    pub detached: bool,
    pub previous: Option<Option<String>>,
}

/// Who hears of reads. Called while the store is locked, so that calls come in
/// order; an observer must not call back into it.
pub trait SyncObserver: Send + Sync {
    /// The project's read errors changed: all of them.
    fn read_errors(&self, _project_id: &str, _errors: &[GitProjectReadError]) {}
    fn branch_changed(&self, _change: BranchChange) {}
}
