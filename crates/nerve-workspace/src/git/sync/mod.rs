//! The server's Git workspace store: summaries per project and details per
//! wanted repository, with a revision that moves only when content changes.
//! Nothing is read without demand; monitor notices only mark entries dirty.

mod demand;
mod policy;
mod ports;
mod reads;
mod state;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use nerve_contracts::{
    GitRepoDetailGetResult, GitWorkspaceRefreshResult, GitWorkspaceSnapshotGetResult,
    GitWorkspaceWatchSyncParams, GitWorkspaceWatchSyncResult,
};
use tokio::sync::{Notify, oneshot, watch};
use tokio::time::Instant;

pub use ports::{BranchChange, RepositoryWatches, SyncObserver, WorkspaceReads};

use self::demand::Demands;
use self::policy::{Demand, Dirty};
use self::state::{Project, Waiter, settle};
use super::Error;
use super::background_fetch::FetchCandidate;
use crate::ServiceError;
use crate::ports::Notices;

/// The most a caller waits for a read; it then gets what is known.
const READ_WAIT: Duration = Duration::from_secs(60);
const MUTATION_WAIT: Duration = Duration::from_secs(10);
const CLOSED: &str = "Git workspace sync is closed";

#[derive(Default)]
struct State {
    /// In the order first asked for.
    projects: Vec<Project>,
    demands: Demands,
    ids: u64,
    /// When the timer pumps next.
    wake_at: Option<u64>,
    closed: bool,
}

impl State {
    fn position(&mut self, project_id: &str) -> usize {
        self.projects
            .iter()
            .position(|project| project.project_id == project_id)
            .unwrap_or_else(|| {
                self.projects.push(Project {
                    project_id: project_id.to_owned(),
                    ..Project::default()
                });
                self.projects.len() - 1
            })
    }

    fn find(&mut self, project_id: &str) -> Option<&mut Project> {
        self.projects
            .iter_mut()
            .find(|project| project.project_id == project_id)
    }

    fn revision(&mut self, project_id: &str) -> u64 {
        self.find(project_id).map_or(0, |project| project.revision)
    }
}

struct Inner {
    reads: Arc<dyn WorkspaceReads>,
    watches: Arc<dyn RepositoryWatches>,
    notices: Arc<dyn Notices>,
    observer: Arc<dyn SyncObserver>,
    started: Instant,
    concurrency: usize,
    state: Mutex<State>,
    /// The reads in flight.
    running: watch::Sender<usize>,
    rearm: Arc<Notify>,
    timing: AtomicBool,
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.rearm.notify_one();
    }
}

#[derive(Clone)]
pub struct GitWorkspaceSync {
    inner: Arc<Inner>,
}

fn closed() -> Error {
    ServiceError::internal(CLOSED).into()
}

/// Resolves when the next read of `waiters`' owner completes; gives up quietly
/// after `timeout`.
fn waiter(waiters: &mut Vec<Waiter>) -> oneshot::Receiver<Result<(), Error>> {
    let (sender, receiver) = oneshot::channel();
    waiters.retain(|waiter| !waiter.is_closed());
    waiters.push(sender);
    receiver
}

async fn wait(
    receiver: oneshot::Receiver<Result<(), Error>>,
    timeout: Duration,
) -> Result<(), Error> {
    match tokio::time::timeout(timeout, receiver).await {
        Ok(Ok(result)) => result,
        _ => Ok(()),
    }
}

impl GitWorkspaceSync {
    pub fn new(
        reads: Arc<dyn WorkspaceReads>,
        watches: Arc<dyn RepositoryWatches>,
        notices: Arc<dyn Notices>,
        observer: Arc<dyn SyncObserver>,
    ) -> Self {
        Self::with_concurrency(reads, watches, notices, observer, policy::CONCURRENCY)
    }

    fn with_concurrency(
        reads: Arc<dyn WorkspaceReads>,
        watches: Arc<dyn RepositoryWatches>,
        notices: Arc<dyn Notices>,
        observer: Arc<dyn SyncObserver>,
        concurrency: usize,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                reads,
                watches,
                notices,
                observer,
                started: Instant::now(),
                concurrency,
                state: Mutex::default(),
                running: watch::Sender::new(0),
                rearm: Arc::default(),
                timing: AtomicBool::new(false),
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn now(&self) -> u64 {
        u64::try_from(self.inner.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    // ── Demand ──

    pub async fn sync(
        &self,
        owner: &str,
        params: GitWorkspaceWatchSyncParams,
    ) -> Result<GitWorkspaceWatchSyncResult, Error> {
        let project_id = params.project_id;
        let revision = {
            let mut state = self.lock();
            if state.closed {
                return Err(closed());
            }
            let at = state.position(&project_id);
            state.demands.set(
                owner,
                &project_id,
                Demand {
                    visible: params.visible,
                    detail: params.detail.unwrap_or_default(),
                    hint: params.hint,
                },
            );
            self.apply_demand(&mut state, at);
            state.projects[at].revision
        };
        let degraded = self.sync_watches(&project_id).await;
        Ok(GitWorkspaceWatchSyncResult { revision, degraded })
    }

    pub async fn clear(&self, owner: &str, project_id: &str) -> GitWorkspaceWatchSyncResult {
        let revision = {
            let mut state = self.lock();
            state.demands.clear(owner, Some(project_id));
            state.demands.forget_sent(owner, Some(project_id));
            let at = state
                .projects
                .iter()
                .position(|project| project.project_id == project_id);
            at.map_or(0, |at| {
                self.apply_demand(&mut state, at);
                state.projects[at].revision
            })
        };
        // Releasing demand cannot fail the caller.
        let _ = self
            .inner
            .watches
            .clear_repositories(owner, project_id)
            .await;
        GitWorkspaceWatchSyncResult {
            revision,
            degraded: false,
        }
    }

    /// The connection is gone. The monitor releases its own watches.
    pub fn release_owner(&self, owner: &str) {
        let mut state = self.lock();
        let projects = state.demands.projects_of(owner);
        state.demands.clear(owner, None);
        state.demands.forget_sent(owner, None);
        for project_id in projects {
            if let Some(at) = state
                .projects
                .iter()
                .position(|project| project.project_id == project_id)
            {
                self.apply_demand(&mut state, at);
            }
        }
    }

    // ── Triggers ──

    /// A monitor notice of a watched repository: marks it, never reads by itself.
    pub fn on_notice(
        &self,
        project_id: &str,
        repo: &str,
        uncertain: bool,
        worktrees_changed: bool,
    ) {
        let now = self.now();
        let mut state = self.lock();
        if state.closed {
            return;
        }
        let Some(project) = state.find(project_id) else {
            return;
        };
        if project.repo(repo).is_none() {
            return;
        }
        if worktrees_changed {
            project.discovery.dirty = Some(Dirty::mark(project.discovery.dirty, now, true));
        }
        if let Some(entry) = project.repo(repo) {
            // An uncertain poll is no evidence of a change: poll slowly instead.
            entry.poll_uncertain = uncertain;
            if !uncertain {
                entry.mark(now, false, false);
            }
        }
        self.pump(&mut state);
    }

    fn mark_entry(&self, state: &mut State, project_id: &str, repo: &str, priority: bool) -> bool {
        if state.closed {
            return false;
        }
        let now = self.now();
        let Some(entry) = state
            .find(project_id)
            .and_then(|project| project.repo(repo))
        else {
            return false;
        };
        entry.mark(now, priority, false);
        entry.mutation |= priority;
        true
    }

    /// Remote refs moved, a background fetch, a finished mutation (`priority`).
    pub fn mark_dirty(&self, project_id: &str, repo: &str, priority: bool) {
        let mut state = self.lock();
        if self.mark_entry(&mut state, project_id, repo, priority) {
            self.pump(&mut state);
        }
    }

    fn mark_discovery(&self, state: &mut State, project_id: &str, priority: bool) -> bool {
        if state.closed {
            return false;
        }
        let now = self.now();
        let Some(project) = state.find(project_id) else {
            return false;
        };
        project.discovery.dirty = Some(Dirty::mark(project.discovery.dirty, now, priority));
        true
    }

    /// Discover the project again (clone, worktree changes); reads only when
    /// wanted.
    pub fn mark_project_dirty(&self, project_id: &str, priority: bool) {
        let mut state = self.lock();
        if self.mark_discovery(&mut state, project_id, priority) {
            self.pump(&mut state);
        }
    }

    /// A mutation finished in `repo`: reads it first and answers with the
    /// revision that includes its effect.
    pub async fn mutated(&self, project_id: &str, repo: &str) -> u64 {
        let receiver = {
            let mut state = self.lock();
            let live = !state.closed
                && state
                    .find(project_id)
                    .and_then(|project| project.repo(repo))
                    .is_some_and(|entry| entry.live);
            if !live {
                return state.revision(project_id);
            }
            self.mark_entry(&mut state, project_id, repo, true);
            let receiver = state
                .find(project_id)
                .and_then(|project| project.repo(repo))
                .map(|entry| waiter(&mut entry.waiters));
            self.pump(&mut state);
            receiver
        };
        if let Some(receiver) = receiver {
            let _ = wait(receiver, MUTATION_WAIT).await;
        }
        self.lock().revision(project_id)
    }

    /// Worktrees were added or removed: discovers first.
    pub async fn rediscovered(&self, project_id: &str) -> u64 {
        let receiver = {
            let mut state = self.lock();
            if !self.mark_discovery(&mut state, project_id, true) {
                return state.revision(project_id);
            }
            let receiver = state
                .find(project_id)
                .map(|project| waiter(&mut project.discovery.waiters));
            self.pump(&mut state);
            receiver
        };
        if let Some(receiver) = receiver {
            let _ = wait(receiver, READ_WAIT).await;
        }
        self.lock().revision(project_id)
    }

    /// A manual refresh; `force` skips the debounce and waits for the reads.
    pub async fn refresh(
        &self,
        project_id: &str,
        repo: Option<&str>,
        force: bool,
    ) -> Result<GitWorkspaceRefreshResult, Error> {
        let mut receivers = Vec::new();
        {
            let now = self.now();
            let mut state = self.lock();
            if state.closed {
                return Err(closed());
            }
            let at = state.position(project_id);
            let demand = state.demands.of_project(project_id);
            let State { projects, ids, .. } = &mut *state;
            let project = &mut projects[at];
            if let Some(repo) = repo.filter(|repo| !repo.is_empty()) {
                let entry = project.entry(repo, ids);
                entry.mark(now, force, false);
                if force {
                    receivers.push(waiter(&mut entry.waiters));
                }
            } else {
                project.discovery.dirty = Some(Dirty::mark(project.discovery.dirty, now, force));
                if force {
                    receivers.push(waiter(&mut project.discovery.waiters));
                }
                for entry in &mut project.repos {
                    if demand.wants_detail(&entry.repo) {
                        entry.mark(now, force, false);
                        if force {
                            receivers.push(waiter(&mut entry.waiters));
                        }
                    }
                }
            }
            self.pump(&mut state);
        }
        futures::future::join_all(
            receivers
                .into_iter()
                .map(|receiver| wait(receiver, READ_WAIT)),
        )
        .await;
        Ok(GitWorkspaceRefreshResult {
            revision: self.lock().revision(project_id),
        })
    }

    /// Repositories with a remote in visible projects.
    pub fn background_fetch_candidates(&self) -> Vec<FetchCandidate> {
        let state = self.lock();
        state
            .projects
            .iter()
            .filter(|project| state.demands.of_project(&project.project_id).visible)
            .flat_map(|project| {
                project.repos.iter().filter_map(|entry| {
                    let summary = entry.summary.as_ref().filter(|s| s.has_remote)?;
                    Some(FetchCandidate {
                        project_id: project.project_id.clone(),
                        repo: entry.repo.clone(),
                        group: summary.worktree_group.clone(),
                        primary: summary.primary_worktree,
                    })
                })
            })
            .collect()
    }

    // ── Reads ──

    pub async fn snapshot(&self, project_id: &str) -> Result<GitWorkspaceSnapshotGetResult, Error> {
        let receiver = {
            let now = self.now();
            let mut state = self.lock();
            if state.closed {
                return Err(closed());
            }
            let at = state.position(project_id);
            let project = &mut state.projects[at];
            let receiver = (!project.loaded).then(|| {
                project.discovery.dirty = Some(Dirty::mark(project.discovery.dirty, now, true));
                waiter(&mut project.discovery.waiters)
            });
            self.pump(&mut state);
            receiver
        };
        if let Some(receiver) = receiver {
            wait(receiver, READ_WAIT).await?;
        }
        let mut state = self.lock();
        let at = state.position(project_id);
        Ok(state.projects[at].view(state.demands.watched(project_id)))
    }

    pub async fn detail(
        &self,
        project_id: &str,
        repo: &str,
    ) -> Result<GitRepoDetailGetResult, Error> {
        let (id, receiver) = {
            let now = self.now();
            let mut state = self.lock();
            if state.closed {
                return Err(closed());
            }
            let at = state.position(project_id);
            let State { projects, ids, .. } = &mut *state;
            let entry = projects[at].entry(repo, ids);
            let id = entry.id;
            let receiver = entry.detail.is_none().then(|| {
                entry.force_detail = true;
                entry.mark(now, true, false);
                waiter(&mut entry.waiters)
            });
            self.pump(&mut state);
            (id, receiver)
        };
        if let Some(receiver) = receiver {
            wait(receiver, READ_WAIT).await?;
        }
        let mut state = self.lock();
        let wanted = state.demands.of_project(project_id).wants_detail(repo);
        let unavailable =
            || Error::from(ServiceError::internal("Repository detail is unavailable"));
        let entry = state
            .find(project_id)
            .and_then(|project| project.by_id(id))
            .ok_or_else(unavailable)?;
        let mut detail = entry.detail.clone().ok_or_else(unavailable)?;
        detail.stale = entry.dirty.is_some() || entry.running;
        // Without demand nothing keeps it fresh, so it is not kept.
        if !wanted {
            entry.detail = None;
        }
        Ok(detail)
    }

    /// Updates what is live after a demand change and schedules what now needs a
    /// read.
    fn apply_demand(&self, state: &mut State, at: usize) {
        let now = self.now();
        let demand = state.demands.of_project(&state.projects[at].project_id);
        let State { projects, ids, .. } = state;
        let project = &mut projects[at];
        let became_visible = demand.visible && !project.visible;
        project.visible = demand.visible;
        if became_visible {
            // The monitor was not watching: everything may have moved.
            project.discovery.dirty = Some(Dirty::mark(project.discovery.dirty, now, true));
        }
        for repo in demand.details.iter().chain(&demand.hints) {
            project.entry(repo, ids);
        }
        for entry in &mut project.repos {
            let wanted = demand.wants_detail(&entry.repo);
            let was_live = entry.live;
            entry.live = demand.visible || wanted;
            if !entry.live {
                entry.degraded = false;
                entry.poll_uncertain = false;
            }
            if !wanted {
                entry.detail = None;
            }
            if entry.live && !was_live && !became_visible {
                entry.mark(now, true, false);
            } else if wanted && entry.detail.is_none() {
                let warm = !demand.details.contains(&entry.repo);
                entry.mark(now, true, warm);
            }
        }
        if let Some(selected) = demand.details.first().filter(|repo| !repo.is_empty()) {
            project.selected = Some(selected.clone());
        }
        self.pump(state);
    }

    /// Mirrors each connection's demand into monitor watches and records which
    /// repositories the monitor cannot watch reliably. Answers whether any is.
    async fn sync_watches(&self, project_id: &str) -> bool {
        let tail = {
            let mut state = self.lock();
            state
                .demands
                .tails
                .entry(project_id.to_owned())
                .or_default()
                .clone()
        };
        let _turn = tail.lock().await;
        let mut any_degraded = false;
        let owners = self.lock().demands.owners_of(project_id);
        for owner in owners {
            let repos = {
                let mut state = self.lock();
                let demand = state.demands.of_owner(&owner, project_id);
                let mut repos = demand.details.clone();
                for hint in &demand.hints {
                    if !repos.contains(hint) {
                        repos.push(hint.clone());
                    }
                }
                if demand.visible
                    && let Some(project) = state.find(project_id)
                {
                    for entry in &project.repos {
                        if entry.summary.is_some() && !repos.contains(&entry.repo) {
                            repos.push(entry.repo.clone());
                        }
                    }
                }
                repos
            };
            let mut targets = Vec::new();
            let mut unresolved = Vec::new();
            for repo in repos {
                match self.inner.reads.resolve_repo_dir(project_id, &repo).await {
                    Ok(directory) => targets.push((repo, directory)),
                    Err(_) => unresolved.push(repo),
                }
            }
            let mut names: Vec<String> = targets.iter().map(|(repo, _)| repo.clone()).collect();
            names.sort();
            let key = (owner.clone(), project_id.to_owned());
            {
                let mut state = self.lock();
                any_degraded |= !unresolved.is_empty();
                let sent = state.demands.sent.get(&key) == Some(&names);
                if let Some(project) = state.find(project_id) {
                    for repo in &unresolved {
                        if let Some(entry) = project.repo(repo) {
                            entry.degraded = true;
                        }
                    }
                    if sent {
                        any_degraded |= names
                            .iter()
                            .any(|repo| project.repo(repo).is_some_and(|entry| entry.degraded));
                    }
                }
                if sent {
                    continue;
                }
            }
            let watched = self
                .inner
                .watches
                .set_repositories(&owner, project_id, targets)
                .await;
            // The owner may have left while its directories were resolved.
            if !self.lock().demands.owners_of(project_id).contains(&owner) {
                let _ = self
                    .inner
                    .watches
                    .clear_repositories(&owner, project_id)
                    .await;
                continue;
            }
            let mut state = self.lock();
            let states = match watched {
                Ok(states) => {
                    state.demands.sent.insert(key, names.clone());
                    states
                }
                Err(_) => {
                    any_degraded = true;
                    Default::default()
                }
            };
            for repo in &names {
                // Not watched: poll slowly.
                let degraded = states.get(repo).copied().unwrap_or(true);
                any_degraded |= degraded;
                if let Some(entry) = state
                    .find(project_id)
                    .and_then(|project| project.repo(repo))
                {
                    entry.degraded = degraded;
                }
            }
        }
        let mut state = self.lock();
        self.pump(&mut state);
        any_degraded
    }

    // ── Shutdown ──

    /// Resolves when no read is running.
    pub async fn idle(&self) {
        let mut running = self.inner.running.subscribe();
        let _ = running.wait_for(|count| *count == 0).await;
    }

    pub async fn close(&self) {
        {
            let mut state = self.lock();
            state.closed = true;
            state.wake_at = None;
            for project in &mut state.projects {
                let waiting = std::mem::take(&mut project.discovery.waiters);
                settle(waiting, Some(&closed()));
                for entry in &mut project.repos {
                    settle(std::mem::take(&mut entry.waiters), Some(&closed()));
                }
            }
        }
        self.inner.rearm.notify_one();
        self.idle().await;
        let mut state = self.lock();
        state.projects.clear();
        state.demands.reset();
    }

    /// Keeps one task that pumps at `wake_at`.
    fn arm(&self, state: &State) {
        if state.wake_at.is_none() {
            return;
        }
        if self.inner.timing.swap(true, Ordering::AcqRel) {
            self.inner.rearm.notify_one();
            return;
        }
        tokio::spawn(timer(Arc::downgrade(&self.inner)));
    }
}

async fn timer(inner: Weak<Inner>) {
    loop {
        let Some(sync) = inner.upgrade().map(|inner| GitWorkspaceSync { inner }) else {
            return;
        };
        let (wake_at, closed) = {
            let state = sync.lock();
            (state.wake_at, state.closed)
        };
        if closed {
            return;
        }
        let started = sync.inner.started;
        let now = sync.now();
        if wake_at.is_some_and(|at| at <= now) {
            let mut state = sync.lock();
            state.wake_at = None;
            sync.pump(&mut state);
            continue;
        }
        // Waiting does not keep the store alive.
        let notify = sync.inner.rearm.clone();
        drop(sync);
        let rearm = notify.notified();
        match wake_at {
            Some(at) => {
                let deadline = started + Duration::from_millis(at);
                tokio::select! {
                    () = tokio::time::sleep_until(deadline) => {}
                    () = rearm => {}
                }
            }
            None => rearm.await,
        }
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
