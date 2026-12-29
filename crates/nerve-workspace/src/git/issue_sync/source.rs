//! The reads synchronization makes, implemented by the Git service.

use async_trait::async_trait;
use nerve_git::lanes::GitCtx;
use tokio_util::sync::CancellationToken;

use crate::git::pr_sync::PrSource;
use crate::git::{GitService, IssueList, PrAvailability};
use crate::github::api::{ApiFailure, Probe};

#[async_trait]
pub trait IssueSource: Send + Sync {
    /// See [`PrSource::remote_key`].
    async fn remote_key(&self, project_id: &str, repo: &str) -> Option<String>;

    /// See [`PrSource::availability`].
    async fn availability(
        &self,
        cancel: CancellationToken,
        project_id: &str,
        repo: &str,
    ) -> Result<(PrAvailability, Option<String>), ApiFailure>;

    /// Whether an issue changed since `etag`.
    async fn probe(
        &self,
        cancel: CancellationToken,
        project_id: &str,
        repo: &str,
        etag: Option<String>,
    ) -> Result<Probe, ApiFailure>;

    async fn open_issues(
        &self,
        cancel: CancellationToken,
        project_id: &str,
        repo: &str,
    ) -> Result<IssueList, ApiFailure>;
}

#[async_trait]
impl IssueSource for GitService {
    async fn remote_key(&self, project_id: &str, repo: &str) -> Option<String> {
        PrSource::remote_key(self, project_id, repo).await
    }

    async fn availability(
        &self,
        cancel: CancellationToken,
        project_id: &str,
        repo: &str,
    ) -> Result<(PrAvailability, Option<String>), ApiFailure> {
        PrSource::availability(self, cancel, project_id, repo).await
    }

    async fn probe(
        &self,
        cancel: CancellationToken,
        project_id: &str,
        repo: &str,
        etag: Option<String>,
    ) -> Result<Probe, ApiFailure> {
        self.probe_issues(&GitCtx::new(cancel), project_id, repo, etag.as_deref())
            .await
    }

    async fn open_issues(
        &self,
        cancel: CancellationToken,
        project_id: &str,
        repo: &str,
    ) -> Result<IssueList, ApiFailure> {
        GitService::open_issues(self, &GitCtx::new(cancel), project_id, repo).await
    }
}
