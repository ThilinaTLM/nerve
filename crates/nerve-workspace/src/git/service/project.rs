//! Discovery and file status over every repository of a project.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use futures::{FutureExt, StreamExt, stream};
use nerve_compat::order::{compare_code_units, locale_compare};
use nerve_contracts::{GitDiscoveryResponse, GitProjectFileStatus, GitProjectFilesStatusGetResult};
use nerve_git::cli::GitError;
use nerve_git::lanes::GitCtx;
use tokio_util::sync::CancellationToken;

use super::summary::SummaryRead;
use super::{Error, GitService, blocking, other};
use crate::git::project_cache::{Loader, Stale};
use crate::git::read::{GitReads, ProjectResult};
use crate::git::{read_error, summary_error};

pub(super) struct ProjectRead {
    project_is_repo: bool,
    results: Vec<ProjectResult>,
    /// Cancelled when the generation is superseded.
    cancel: CancellationToken,
    stale: Stale,
}

fn loader(reads: GitReads, root: String) -> Loader<ProjectRead> {
    Arc::new(move |cancel, stale| {
        let (reads, root) = (reads.clone(), root.clone());
        async move {
            let ctx = GitCtx::new(cancel.clone());
            let discovery = reads.discover_project(&ctx, Path::new(&root)).await?;
            let results = reads
                .project_snapshots(&ctx, discovery.repositories, true)
                .await?;
            Ok(ProjectRead {
                project_is_repo: discovery.project_is_repo,
                results,
                cancel,
                stale,
            })
        }
        .boxed()
    })
}

impl GitService {
    async fn project_root(&self, project_id: &str) -> Result<PathBuf, Error> {
        let directory = self.project(project_id)?.directory;
        blocking(move || nerve_compat::path::realpath(directory).map_err(other)).await
    }

    async fn project_read(
        &self,
        project_id: &str,
        refresh: bool,
    ) -> Result<Arc<ProjectRead>, Error> {
        let root = self.project_root(project_id).await?;
        let root = root.to_string_lossy().into_owned();
        if refresh {
            self.invalidate_project_reads(project_id, false);
        }
        let load = loader(self.reads().clone(), root.clone());
        self.inner
            .project_reads
            .get(project_id, &root, load, refresh)
            .await
    }

    /// The repositories of a project; no status reads.
    pub async fn list_repository_paths(
        &self,
        ctx: &GitCtx,
        project_id: &str,
    ) -> Result<Vec<String>, Error> {
        let root = self.project_root(project_id).await?;
        let discovery = self.reads().discover_project(ctx, &root).await?;
        let mut paths: Vec<String> = discovery
            .repositories
            .into_iter()
            .map(|repository| repository.relative_path)
            .collect();
        paths.sort_by(|a, b| compare_code_units(a, b));
        Ok(paths)
    }

    pub async fn discover_repos(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        refresh: bool,
    ) -> Result<GitDiscoveryResponse, Error> {
        let project = self.project(project_id)?;
        let read = self.project_read(project_id, refresh).await?;
        let summaries: Vec<_> = read
            .results
            .iter()
            .map(|result| self.project_summary(ctx, &project.name, result).boxed())
            .collect();
        let results: Vec<_> = stream::iter(summaries).buffer_unordered(4).collect().await;
        if read.cancel.is_cancelled() {
            return Err(GitError::Cancelled.into());
        }
        let (mut repos, mut errors) = (Vec::new(), Vec::new());
        for result in results {
            match result {
                Ok(repo) => repos.push(repo),
                Err(error) => errors.push(error),
            }
        }
        repos.sort_by(|a, b| locale_compare(&a.relative_path, &b.relative_path));
        errors.sort_by(|a, b| locale_compare(&a.repo, &b.repo));
        Ok(GitDiscoveryResponse {
            stale: read.stale.load(Ordering::Acquire).then_some(true),
            project_is_repo: read.project_is_repo,
            repos,
            errors: Some(errors),
        })
    }

    async fn project_summary(
        &self,
        ctx: &GitCtx,
        project_name: &str,
        result: &ProjectResult,
    ) -> Result<nerve_contracts::GitRepoSummary, nerve_contracts::GitProjectReadError> {
        let repository = &result.repository;
        let status = match &result.snapshot {
            Ok(snapshot) => &snapshot.status,
            Err(error) => return Err(read_error(&repository.relative_path, error)),
        };
        let files: Vec<_> = status
            .files
            .iter()
            .filter(|file| file.index != "!" && file.worktree != "!")
            .cloned()
            .collect();
        let dir = Path::new(&repository.work_dir);
        let name = if repository.relative_path == "." {
            project_name.to_string()
        } else {
            dir.file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
        };
        let input = SummaryRead {
            branch: &status.branch,
            files: &files,
            metadata: None,
        };
        self.summarize_repo(ctx, dir, &repository.relative_path, &name, Some(input))
            .await
            .map_err(|_| summary_error(&repository.relative_path))
    }

    /// Follows the newer read when an invalidation supersedes its own: a caller
    /// would otherwise wait for a change notice that a clean project never sends.
    pub async fn project_file_status(
        &self,
        project_id: &str,
        refresh: bool,
    ) -> Result<GitProjectFilesStatusGetResult, Error> {
        let mut result = self.project_read(project_id, refresh).await;
        while result.as_ref().is_err_and(Error::is_cancelled) {
            // Not a refresh again: two of them would supersede each other.
            result = self.project_read(project_id, false).await;
        }
        let read = result?;
        let (mut files, mut errors) = (Vec::new(), Vec::new());
        for result in &read.results {
            let repo = &result.repository.relative_path;
            let snapshot = match &result.snapshot {
                Ok(snapshot) => snapshot,
                Err(error) => {
                    errors.push(read_error(repo, error));
                    continue;
                }
            };
            let prefix = if repo == "." {
                String::new()
            } else {
                format!("{repo}/")
            };
            for file in &snapshot.status.files {
                let path = file.path.strip_suffix('/').unwrap_or(&file.path);
                files.push(GitProjectFileStatus {
                    path: format!("{prefix}{path}"),
                    renamed_from: file
                        .renamed_from
                        .as_ref()
                        .map(|from| format!("{prefix}{from}")),
                    index: file.index.clone(),
                    worktree: file.worktree.clone(),
                    staged: file.staged,
                    untracked: file.untracked,
                    repo: repo.clone(),
                });
            }
        }
        files.sort_by(|a, b| locale_compare(&a.path, &b.path));
        errors.sort_by(|a, b| locale_compare(&a.repo, &b.repo));
        Ok(GitProjectFilesStatusGetResult {
            stale: read.stale.load(Ordering::Acquire).then_some(true),
            files,
            errors: Some(errors),
        })
    }
}
