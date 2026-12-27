//! Planning the reads, running them and publishing what changed.

use nerve_contracts::{GitDiscoveryResponse, GitOverviewResponse, GitRepoSummary};
use serde_json::json;

use super::policy::{self, Dirty, Priority, STRUCTURE_CHECK_MS, next_uncertain_poll};
use super::ports::BranchChange;
use super::state::{Project, Repo, Waiter, settle};
use super::{GitWorkspaceSync, State};
use crate::git::{Error, read_error_from};

/// Most repository paths one change notice names.
const NOTICE_REPOS: usize = 512;
/// Reads in a row that may be superseded before the repository counts as failed.
const MAX_SUPERSEDED: u32 = 5;

enum Target {
    Discovery(String),
    Repository(String, u64),
}

/// A repository read about to start.
struct RepoRead {
    project_id: String,
    repo: String,
    id: u64,
    waiters: Vec<Waiter>,
    force_detail: bool,
    need_detail: bool,
}

struct DiscoveryRead {
    project_id: String,
    started_at: u64,
    refresh: bool,
    waiters: Vec<Waiter>,
}

struct RepoOutcome {
    overview: Option<GitOverviewResponse>,
    signature: String,
    summary: GitRepoSummary,
}

#[derive(Default)]
struct Changes {
    repos: Vec<String>,
    detail: Vec<String>,
}

/// Counts one read as running until dropped, then plans again.
struct Running(GitWorkspaceSync);

impl Drop for Running {
    fn drop(&mut self) {
        let sync = &self.0;
        sync.inner.running.send_modify(|count| *count -= 1);
        let mut state = sync.lock();
        sync.pump(&mut state);
    }
}

/// Drops a repository that no longer exists; the waiters of its finished read
/// fail with `error`, or resolve without one.
fn forget(project: &mut Project, id: u64, settled: Vec<Waiter>, error: Option<&Error>) {
    settle(settled, error);
    project.forget(id);
}

/// Discovery dropped the entry, or no longer reports it.
fn is_vanished(project: &mut Project, id: u64) -> bool {
    let loaded = project.loaded;
    let Some(repo) = project.by_id(id).map(|entry| entry.repo.clone()) else {
        return true;
    };
    loaded && !project.discovered.contains(&repo)
}

/// Discovery read this repository's summary at `started_at`: older summary marks
/// are settled. Wanted or forced detail still needs its own read.
fn settle_by_summary_read(entry: &mut Repo, started_at: u64, detail_wanted: bool) {
    let settled = entry.dirty.is_some_and(|dirty| dirty.last_at <= started_at);
    if !settled || entry.running || entry.force_detail || detail_wanted {
        return;
    }
    entry.dirty = None;
    entry.mutation = false;
    entry.warm_only = false;
    settle(std::mem::take(&mut entry.waiters), None);
}

impl GitWorkspaceSync {
    /// Plans and starts reads and arms the timer. Idempotent.
    pub(super) fn pump(&self, state: &mut State) {
        if state.closed {
            return;
        }
        let now = self.now();
        let mut candidates: Vec<(Target, Priority, Dirty)> = Vec::new();
        let mut poll_wake: Option<u64> = None;
        let mut checks = Vec::new();
        for project in &mut state.projects {
            let demand = state.demands.of_project(&project.project_id);
            if let Some(dirty) = project.discovery.dirty
                && !project.discovery.running
                && (demand.visible || dirty.immediate)
            {
                let priority = if dirty.immediate {
                    Priority::Detail
                } else {
                    Priority::Selected
                };
                candidates.push((
                    Target::Discovery(project.project_id.clone()),
                    priority,
                    dirty,
                ));
            }
            if demand.visible && project.loaded && !project.checking_structure {
                if project.next_structure_check <= now {
                    project.checking_structure = true;
                    checks.push(project.project_id.clone());
                } else {
                    let at = project.next_structure_check;
                    poll_wake = Some(poll_wake.map_or(at, |wake| wake.min(at)));
                }
            }
            for entry in &mut project.repos {
                if entry.live
                    && entry.dirty.is_none()
                    && !entry.running
                    && (entry.degraded || entry.poll_uncertain)
                {
                    let at = next_uncertain_poll(entry.last_read_at, now);
                    if at <= now {
                        entry.mark(now, false, false);
                    } else {
                        poll_wake = Some(poll_wake.map_or(at, |wake| wake.min(at)));
                    }
                }
                let Some(dirty) = entry.dirty.filter(|_| !entry.running) else {
                    continue;
                };
                let priority = demand
                    .priority(
                        &entry.repo,
                        project.selected.as_deref(),
                        entry.mutation,
                        entry.warm_only,
                    )
                    .or_else(|| dirty.immediate.then_some(Priority::Detail));
                if let Some(priority) = priority {
                    let target = Target::Repository(project.project_id.clone(), entry.id);
                    candidates.push((target, priority, dirty));
                }
            }
        }
        for project_id in checks {
            self.check_structure(project_id);
        }
        let running = *self.inner.running.borrow();
        let (start, wake_at) = policy::plan(candidates, now, running, self.inner.concurrency);
        for target in start {
            match target {
                Target::Discovery(project_id) => self.start_discovery(state, project_id),
                Target::Repository(project_id, id) => self.start_repo(state, project_id, id),
            }
        }
        state.wake_at = [wake_at, poll_wake].into_iter().flatten().min();
        self.arm(state);
    }

    fn running(&self) -> Running {
        self.inner.running.send_modify(|count| *count += 1);
        Running(self.clone())
    }

    fn start_repo(&self, state: &mut State, project_id: String, id: u64) {
        let demand = state.demands.of_project(&project_id);
        let Some(entry) = state
            .find(&project_id)
            .and_then(|project| project.by_id(id))
        else {
            return;
        };
        let force_detail = entry.force_detail;
        let read = RepoRead {
            repo: entry.repo.clone(),
            id,
            waiters: std::mem::take(&mut entry.waiters),
            force_detail,
            need_detail: force_detail || demand.wants_detail(&entry.repo),
            project_id,
        };
        entry.dirty = None;
        entry.mutation = false;
        entry.warm_only = false;
        entry.force_detail = false;
        entry.running = true;
        let guard = self.running();
        tokio::spawn(async move {
            let outcome = guard.0.read_repo(&read).await;
            guard.0.finish_repo(read, outcome);
        });
    }

    async fn read_repo(&self, read: &RepoRead) -> Result<RepoOutcome, Error> {
        let reads = &self.inner.reads;
        let (project_id, repo) = (read.project_id.as_str(), read.repo.as_str());
        // Only wanted detail pays for the file list.
        let overview = if read.need_detail {
            Some(reads.overview(project_id, repo).await?)
        } else {
            None
        };
        let mut signature = String::new();
        if let Some(overview) = &overview {
            let directory = reads.resolve_repo_dir(project_id, repo).await?;
            let paths = overview
                .files
                .iter()
                .map(|file| file.path.clone())
                .collect();
            signature = reads.file_signature(&directory, paths).await;
        }
        let summary = match &overview {
            Some(overview) => overview.repo.clone(),
            None => reads.repo_summary(project_id, repo).await?,
        };
        Ok(RepoOutcome {
            overview,
            signature,
            summary,
        })
    }

    fn finish_repo(&self, mut read: RepoRead, outcome: Result<RepoOutcome, Error>) {
        let now = self.now();
        let mut state = self.lock();
        let closed = state.closed;
        let Some(project) = state.find(&read.project_id) else {
            return;
        };
        let revision = project.revision;
        let project_id = read.project_id.clone();
        match outcome {
            Ok(outcome) => {
                // Discovery dropped the repository while this read ran.
                let Some(entry) = project.by_id(read.id) else {
                    settle(read.waiters, None);
                    return;
                };
                entry.last_read_at = Some(now);
                entry.running = false;
                entry.superseded = 0;
                let mut changes = Changes::default();
                let had_failure = entry.failed.take().is_some();
                let changed = self.set_summary(&project_id, entry, outcome.summary);
                if changed || had_failure {
                    changes.repos.push(entry.repo.clone());
                }
                if let Some(overview) = &outcome.overview {
                    if entry.apply_detail(&project_id, revision, overview, outcome.signature) {
                        changes.detail.push(entry.repo.clone());
                    }
                    if overview.stale == Some(true) {
                        entry.mark(now, false, false);
                    }
                }
                self.emit(project, closed, changes, false);
                settle(read.waiters, None);
            }
            Err(error) => {
                let superseded = error.is_cancelled()
                    && project.by_id(read.id).is_some_and(|entry| {
                        entry.running = false;
                        entry.superseded += 1;
                        entry.superseded < MAX_SUPERSEDED
                    });
                if superseded {
                    // A newer invalidation aborted the read: read again.
                    if let Some(entry) = project.by_id(read.id) {
                        entry.force_detail |= read.force_detail;
                        entry.mark(now, false, false);
                        read.waiters.append(&mut entry.waiters);
                        entry.waiters = read.waiters;
                    }
                } else if is_vanished(project, read.id) {
                    // Not a read error: the repository is gone and unreported.
                    forget(project, read.id, read.waiters, Some(&error));
                } else {
                    let before = project.errors();
                    let mut repo = None;
                    if let Some(entry) = project.by_id(read.id) {
                        entry.running = false;
                        entry.superseded = 0;
                        entry.failed = Some(read_error_from(&entry.repo, &error));
                        entry.last_read_at = Some(now);
                        repo = Some(entry.repo.clone());
                    }
                    if before != project.errors() {
                        let changes = Changes {
                            repos: repo.into_iter().collect(),
                            detail: Vec::new(),
                        };
                        self.emit(project, closed, changes, false);
                    }
                    settle(read.waiters, Some(&error));
                }
            }
        }
    }

    /// Returns whether the summary's content changed.
    fn set_summary(&self, project_id: &str, entry: &mut Repo, summary: GitRepoSummary) -> bool {
        if entry.summary.as_ref() == Some(&summary) {
            return false;
        }
        let previous = entry.summary.as_ref();
        let moved = previous.is_none_or(|previous| {
            previous.current_branch != summary.current_branch
                || previous.detached != summary.detached
        });
        if moved {
            self.inner.observer.branch_changed(BranchChange {
                project_id: project_id.to_owned(),
                repo: entry.repo.clone(),
                branch: summary.current_branch.clone(),
                detached: summary.detached,
                previous: previous.map(|previous| previous.current_branch.clone()),
            });
        }
        entry.summary = Some(summary);
        true
    }

    fn start_discovery(&self, state: &mut State, project_id: String) {
        let now = self.now();
        let Some(project) = state.find(&project_id) else {
            return;
        };
        let read = DiscoveryRead {
            started_at: now,
            refresh: project.loaded && project.discovery.dirty.is_some_and(|dirty| dirty.immediate),
            waiters: std::mem::take(&mut project.discovery.waiters),
            project_id,
        };
        project.discovery.dirty = None;
        project.discovery.running = true;
        let guard = self.running();
        tokio::spawn(async move {
            let result = guard
                .0
                .inner
                .reads
                .discover_repos(&read.project_id, read.refresh)
                .await;
            guard.0.finish_discovery(read, result).await;
        });
    }

    async fn finish_discovery(
        &self,
        mut read: DiscoveryRead,
        result: Result<GitDiscoveryResponse, Error>,
    ) {
        let project_id = read.project_id.clone();
        {
            let now = self.now();
            let mut state = self.lock();
            let closed = state.closed;
            let demand = state.demands.of_project(&project_id);
            let State { projects, ids, .. } = &mut *state;
            let Some(project) = projects
                .iter_mut()
                .find(|project| project.project_id == project_id)
            else {
                return;
            };
            project.discovery.running = false;
            let result = match result {
                Ok(result) => result,
                Err(error) if error.is_cancelled() => {
                    project.discovery.dirty =
                        Some(Dirty::mark(project.discovery.dirty, now, false));
                    read.waiters.append(&mut project.discovery.waiters);
                    project.discovery.waiters = read.waiters;
                    return;
                }
                Err(error) => {
                    settle(read.waiters, Some(&error));
                    return;
                }
            };
            let mut changes = Changes::default();
            let mut seen = Vec::new();
            for summary in result.repos {
                seen.push(summary.relative_path.clone());
                let entry = project.entry(&summary.relative_path, ids);
                entry.live |= demand.visible;
                entry.last_read_at = Some(now);
                entry.failed = None;
                if self.set_summary(&project_id, entry, summary) {
                    changes.repos.push(entry.repo.clone());
                }
                let detail_wanted = demand.wants_detail(&entry.repo);
                settle_by_summary_read(entry, read.started_at, detail_wanted);
            }
            let errors = result.errors.unwrap_or_default();
            let errored: Vec<&str> = errors.iter().map(|error| error.repo.as_str()).collect();
            // Discovery is authoritative: vanished repositories go even while
            // wanted.
            let vanished: Vec<(u64, String)> = project
                .repos
                .iter()
                .filter(|entry| {
                    entry.summary.is_some()
                        && !seen.contains(&entry.repo)
                        && !errored.contains(&entry.repo.as_str())
                })
                .map(|entry| (entry.id, entry.repo.clone()))
                .collect();
            for (id, repo) in vanished {
                project.forget(id);
                changes.repos.push(repo);
            }
            for repo in errored {
                if !seen.iter().any(|path| path == repo) {
                    seen.push(repo.to_owned());
                }
            }
            project.discovered = seen;
            project.next_structure_check = self.now() + STRUCTURE_CHECK_MS;
            let errors_changed = errors != project.discovery_errors;
            project.discovery_errors = errors;
            let structural = !project.loaded
                || result.project_is_repo != project.project_is_repo
                || errors_changed;
            project.loaded = true;
            project.project_is_repo = result.project_is_repo;
            if result.stale == Some(true) {
                project.discovery.dirty = Some(Dirty::mark(None, now, false));
            }
            self.emit(project, closed, changes, structural);
            settle(read.waiters, None);
        }
        // New repositories need monitor watches.
        let sync = self.clone();
        tokio::spawn(async move {
            sync.sync_watches(&project_id).await;
        });
    }

    /// Covers what monitor notices cannot: repositories and worktrees created or
    /// removed anywhere in the project. No status reads.
    fn check_structure(&self, project_id: String) {
        let guard = self.running();
        tokio::spawn(async move {
            let paths = guard.0.inner.reads.list_repository_paths(&project_id).await;
            let now = guard.0.now();
            let mut state = guard.0.lock();
            let Some(project) = state.find(&project_id) else {
                return;
            };
            // A failed check is retried by the next one.
            if let Ok(paths) = paths {
                let same = paths.len() == project.discovered.len()
                    && paths.iter().all(|path| project.discovered.contains(path));
                if !same {
                    project.discovery.dirty = Some(Dirty::mark(project.discovery.dirty, now, true));
                }
            }
            project.checking_structure = false;
            project.next_structure_check = now + STRUCTURE_CHECK_MS;
            drop(state);
        });
    }

    /// Moves the revision once and tells the clients, when anything changed.
    fn emit(&self, project: &mut Project, closed: bool, changes: Changes, structural: bool) {
        if changes.repos.is_empty() && changes.detail.is_empty() && !structural {
            return;
        }
        if let Some(errors) = project.changed_errors() {
            self.inner
                .observer
                .read_errors(&project.project_id, &errors);
        }
        project.revision += 1;
        let revision = project.revision;
        for repo in &changes.detail {
            if let Some(entry) = project.repo(repo) {
                entry.detail_revision = Some(revision);
                if let Some(detail) = &mut entry.detail {
                    detail.revision = revision;
                }
            }
        }
        if closed {
            return;
        }
        let repos = &changes.repos[..changes.repos.len().min(NOTICE_REPOS)];
        let detail = &changes.detail[..changes.detail.len().min(NOTICE_REPOS)];
        self.inner.notices.publish(
            "git.workspace.changed",
            json!({
                "projectId": project.project_id,
                "revision": revision,
                "repos": repos,
                "detail": detail,
            }),
        );
    }
}
