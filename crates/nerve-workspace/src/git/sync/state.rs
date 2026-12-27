//! The projects and repositories the store holds.

use nerve_compat::order::locale_compare;
use nerve_contracts::{
    GitFileChange, GitOverviewResponse, GitProjectReadError, GitRepoDetailGetResult,
    GitRepoSummary, GitStashEntry, GitWorkspaceSnapshotGetResult,
};
use tokio::sync::oneshot;

use super::policy::Dirty;
use crate::git::Error;

pub(crate) type Waiter = oneshot::Sender<Result<(), Error>>;

pub(crate) fn settle(waiters: Vec<Waiter>, error: Option<&Error>) {
    for waiter in waiters {
        // The caller may have given up.
        let _ = waiter.send(error.map_or(Ok(()), |error| Err(error.clone())));
    }
}

/// The parts of a detail whose change moves its revision.
#[derive(PartialEq)]
struct DetailContent {
    files: Vec<GitFileChange>,
    counts: (u64, u64, u64),
    /// Without their ages, which move with the clock.
    stashes: Vec<(u64, String, String, String)>,
    /// Sizes and times of the files; not part of the answer.
    signature: String,
}

#[derive(Default)]
pub(crate) struct Repo {
    /// Tells a repository from a later one at the same path.
    pub id: u64,
    pub repo: String,
    pub summary: Option<GitRepoSummary>,
    pub detail: Option<GitRepoDetailGetResult>,
    detail_content: Option<DetailContent>,
    pub detail_revision: Option<u64>,
    pub dirty: Option<Dirty>,
    pub mutation: bool,
    /// The pending mark only warms a hinted repository's detail.
    pub warm_only: bool,
    pub force_detail: bool,
    pub live: bool,
    pub running: bool,
    /// The monitor cannot watch it reliably.
    pub degraded: bool,
    /// A monitor poll failed since the last proven change.
    pub poll_uncertain: bool,
    pub last_read_at: Option<u64>,
    /// Reads in a row that a newer invalidation aborted.
    pub superseded: u32,
    pub failed: Option<GitProjectReadError>,
    pub waiters: Vec<Waiter>,
}

impl Repo {
    pub fn mark(&mut self, now: u64, immediate: bool, warm: bool) {
        self.warm_only = warm && (self.dirty.is_none() || self.warm_only);
        self.dirty = Some(Dirty::mark(self.dirty, now, immediate));
    }

    /// Stores an overview's detail; `true` when its content changed.
    pub fn apply_detail(
        &mut self,
        project_id: &str,
        project_revision: u64,
        overview: &GitOverviewResponse,
        signature: String,
    ) -> bool {
        let content = DetailContent {
            files: overview.files.clone(),
            counts: (
                overview.staged_count,
                overview.unstaged_count,
                overview.untracked_count,
            ),
            stashes: overview
                .stashes
                .iter()
                .map(|stash: &GitStashEntry| {
                    (
                        stash.index,
                        stash.ref_.clone(),
                        stash.hash.clone(),
                        stash.message.clone(),
                    )
                })
                .collect(),
            signature,
        };
        let changed = self.detail_content.as_ref() != Some(&content);
        if !changed && let Some(detail) = &mut self.detail {
            detail.stashes.clone_from(&overview.stashes);
            return false;
        }
        self.detail_content = Some(content);
        self.detail = Some(GitRepoDetailGetResult {
            project_id: project_id.to_owned(),
            repo: self.repo.clone(),
            revision: self.detail_revision.unwrap_or(project_revision),
            files: overview.files.clone(),
            staged_count: overview.staged_count,
            unstaged_count: overview.unstaged_count,
            untracked_count: overview.untracked_count,
            stashes: overview.stashes.clone(),
            stale: false,
        });
        changed
    }
}

#[derive(Default)]
pub(crate) struct Discovery {
    pub dirty: Option<Dirty>,
    pub running: bool,
    pub waiters: Vec<Waiter>,
}

#[derive(Default)]
pub(crate) struct Project {
    pub project_id: String,
    pub revision: u64,
    pub loaded: bool,
    pub project_is_repo: bool,
    pub discovery_errors: Vec<GitProjectReadError>,
    /// The errors last reported to the observer.
    pub reported_errors: Vec<GitProjectReadError>,
    /// In the order first seen.
    pub repos: Vec<Repo>,
    pub visible: bool,
    pub selected: Option<String>,
    /// The paths the last discovery reported.
    pub discovered: Vec<String>,
    pub checking_structure: bool,
    pub next_structure_check: u64,
    pub discovery: Discovery,
}

impl Project {
    pub fn repo(&mut self, repo: &str) -> Option<&mut Repo> {
        self.repos.iter_mut().find(|entry| entry.repo == repo)
    }

    pub fn by_id(&mut self, id: u64) -> Option<&mut Repo> {
        self.repos.iter_mut().find(|entry| entry.id == id)
    }

    /// The entry of `repo`, created when new.
    pub fn entry(&mut self, repo: &str, ids: &mut u64) -> &mut Repo {
        let at = self
            .repos
            .iter()
            .position(|entry| entry.repo == repo)
            .unwrap_or_else(|| {
                *ids += 1;
                self.repos.push(Repo {
                    id: *ids,
                    repo: repo.to_owned(),
                    ..Repo::default()
                });
                self.repos.len() - 1
            });
        &mut self.repos[at]
    }

    /// Drops a repository that no longer exists; its pending reads fail.
    pub fn forget(&mut self, id: u64) {
        if let Some(at) = self.repos.iter().position(|entry| entry.id == id) {
            let entry = self.repos.remove(at);
            let gone = crate::ServiceError::internal(format!(
                "Repository {} no longer exists",
                entry.repo
            ));
            settle(entry.waiters, Some(&gone.into()));
        }
    }

    pub fn errors(&self) -> Vec<GitProjectReadError> {
        let failed: Vec<_> = self
            .repos
            .iter()
            .filter_map(|entry| entry.failed.clone())
            .collect();
        let mut errors: Vec<_> = self
            .discovery_errors
            .iter()
            .filter(|error| !failed.iter().any(|f| f.repo == error.repo))
            .cloned()
            .collect();
        errors.extend(failed);
        errors.sort_by(|a, b| locale_compare(&a.repo, &b.repo));
        errors
    }

    /// The errors, when they changed since the last report.
    pub fn changed_errors(&mut self) -> Option<Vec<GitProjectReadError>> {
        let errors = self.errors();
        if errors == self.reported_errors {
            return None;
        }
        self.reported_errors.clone_from(&errors);
        Some(errors)
    }

    pub fn view(&self, watched: bool) -> GitWorkspaceSnapshotGetResult {
        let mut summaries: Vec<_> = self
            .repos
            .iter()
            .filter_map(|entry| entry.summary.clone())
            .collect();
        summaries.sort_by(|a, b| locale_compare(&a.relative_path, &b.relative_path));
        let mut stale_repos: Vec<String> = self
            .repos
            .iter()
            .filter(|entry| {
                entry.summary.is_some()
                    && (!watched
                        || entry.dirty.is_some()
                        || entry.running
                        || entry.failed.is_some()
                        || entry.degraded
                        || entry.poll_uncertain)
            })
            .map(|entry| entry.repo.clone())
            .collect();
        stale_repos.sort_by(|a, b| nerve_compat::order::compare_code_units(a, b));
        GitWorkspaceSnapshotGetResult {
            project_id: self.project_id.clone(),
            revision: self.revision,
            loaded: self.loaded,
            project_is_repo: self.project_is_repo,
            summaries,
            errors: self.errors(),
            stale: !watched
                || self.discovery.dirty.is_some()
                || self.discovery.running
                || !stale_repos.is_empty(),
            stale_repos,
        }
    }
}
