//! The reads synchronization makes, implemented by the Git service.

use async_trait::async_trait;
use nerve_git::lanes::GitCtx;
use tokio_util::sync::CancellationToken;

use crate::git::GitService;
use crate::git::{PrAvailability, PrSummaries};
use crate::github::api::{ApiFailure, Probe};

#[async_trait]
pub trait PrSource: Send + Sync {
    /// `host/owner/name`, lowercase, of the path's GitHub remote: the key
    /// worktrees and clones of one repository share.
    async fn remote_key(&self, project_id: &str, repo: &str) -> Option<String>;

    /// Local remote and `gh`'s token only, with the repository's URL.
    async fn availability(
        &self,
        cancel: CancellationToken,
        project_id: &str,
        repo: &str,
    ) -> Result<(PrAvailability, Option<String>), ApiFailure>;

    async fn summaries(
        &self,
        cancel: CancellationToken,
        project_id: &str,
        repo: &str,
        numbers: Option<Vec<u64>>,
        branches: Vec<String>,
    ) -> Result<PrSummaries, ApiFailure>;

    async fn probe_pulls(
        &self,
        cancel: CancellationToken,
        project_id: &str,
        repo: &str,
        etag: Option<String>,
    ) -> Result<Probe, ApiFailure>;

    /// The check runs and the combined status of a commit.
    async fn probe_checks(
        &self,
        cancel: CancellationToken,
        project_id: &str,
        repo: &str,
        sha: &str,
        etags: (Option<String>, Option<String>),
    ) -> Result<(Probe, Probe), ApiFailure>;
}

#[async_trait]
impl PrSource for GitService {
    async fn remote_key(&self, project_id: &str, repo: &str) -> Option<String> {
        let dir = self.resolve_repo_dir(project_id, repo).await.ok()?;
        let stable = self.stable_metadata(&GitCtx::default(), &dir).await.ok()?;
        let github = stable.remote_state.github_repository.as_ref()?;
        Some(format!("github.com/{}/{}", github.owner, github.repo).to_lowercase())
    }

    async fn availability(
        &self,
        cancel: CancellationToken,
        project_id: &str,
        repo: &str,
    ) -> Result<(PrAvailability, Option<String>), ApiFailure> {
        Ok(self
            .pr_sync_availability(&GitCtx::new(cancel), project_id, repo)
            .await?)
    }

    async fn summaries(
        &self,
        cancel: CancellationToken,
        project_id: &str,
        repo: &str,
        numbers: Option<Vec<u64>>,
        branches: Vec<String>,
    ) -> Result<PrSummaries, ApiFailure> {
        self.fetch_pr_summaries(
            &GitCtx::new(cancel),
            project_id,
            repo,
            numbers.as_deref(),
            &branches,
        )
        .await
    }

    async fn probe_pulls(
        &self,
        cancel: CancellationToken,
        project_id: &str,
        repo: &str,
        etag: Option<String>,
    ) -> Result<Probe, ApiFailure> {
        self.probe_pull_requests(&GitCtx::new(cancel), project_id, repo, etag.as_deref())
            .await
    }

    async fn probe_checks(
        &self,
        cancel: CancellationToken,
        project_id: &str,
        repo: &str,
        sha: &str,
        etags: (Option<String>, Option<String>),
    ) -> Result<(Probe, Probe), ApiFailure> {
        let etags = (etags.0.as_deref(), etags.1.as_deref());
        self.probe_pr_checks(&GitCtx::new(cancel), project_id, repo, sha, etags)
            .await
    }
}
