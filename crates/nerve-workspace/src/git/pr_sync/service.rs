//! Who watches which path, the shared state of each remote, and the client API.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures::future::{BoxFuture, FutureExt, Shared};
use nerve_contracts::{
    GithubPrChangedNotice, GithubPrSnapshot, GithubPrSyncStatus, GithubPrWatchSyncParams,
};
use tokio::task::AbortHandle;
use tokio_util::sync::CancellationToken;

use super::budget::RateBudget;
use super::checks::{CommitStatus, RestCheckRun};
use super::policy::{
    PrDemand, PrDiff, ProbeInput, ProbePolicy, WatchRegistry, diff_prs, next_pr_probe, retain_prs,
    unsettled_prs, with_branch_demand,
};
use super::source::PrSource;
use crate::git::sync::BranchChange;
use crate::ports::Notices;

/// A path's remote is re-resolved at most this often.
const RESOLVE_TTL_MS: i64 = 300_000;
const AWAITING_MS: i64 = 600_000;

/// Unix milliseconds.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

type Done = Shared<BoxFuture<'static, ()>>;
type Action = Box<dyn FnOnce(&Inner, &mut State, &str) + Send>;

/// The open pull requests of a path for completions and suggestions.
#[derive(Clone, Debug, PartialEq)]
pub struct CachedOpenPrs {
    pub snapshot: GithubPrSnapshot,
    /// `fresh`, `stale` or `unavailable`.
    pub status: &'static str,
    pub refreshing: bool,
    pub failure_code: Option<&'static str>,
}

pub(super) struct Entry {
    /// Tells a removed entry from its successor under the same key.
    pub id: u64,
    pub host: String,
    /// Path keys, in binding order.
    pub paths: Vec<String>,
    /// Shared state; the project and path are filled in per path.
    pub snapshot: GithubPrSnapshot,
    pub etag: Option<String>,
    pub last_probe: Option<i64>,
    pub branch_requests: Vec<String>,
    pub fingerprints: HashMap<i64, String>,
    pub signal_at: Option<i64>,
    pub awaiting: HashMap<String, i64>,
    /// Backoff after other errors; rate limits are in the host's budget.
    pub backoff_until: Option<i64>,
    /// Claimed start of the next probe cycle in the host's budget.
    slot: Option<i64>,
    pub poll_interval_ms: i64,
    timer: Option<AbortHandle>,
    pub flight: Option<Done>,
    pub requested: Vec<i64>,
    pub checks: HashMap<String, Checks>,
}

#[derive(Clone, Default)]
pub(super) struct Checks {
    pub runs: Vec<RestCheckRun>,
    pub status: CommitStatus,
    pub runs_tag: Option<String>,
    pub status_tag: Option<String>,
    pub first_at: i64,
    pub at: i64,
}

pub(super) struct PathRef {
    pub project_id: String,
    pub repo: String,
    /// The key of the entry, once the remote is resolved.
    pub entry: Option<String>,
    ready: Done,
    pub resolved_at: i64,
    resolving: bool,
    /// The branch the workspace sync reported; `None`: detached or unknown.
    branch: Option<String>,
    /// What waits for the entry, in order.
    pending: Vec<Action>,
}

#[derive(Default)]
pub(super) struct State {
    pub entries: HashMap<String, Entry>,
    pub refs: HashMap<String, PathRef>,
    pub budgets: HashMap<String, RateBudget>,
    pub watches: WatchRegistry,
    closed: bool,
    next_id: u64,
}

pub(super) struct Inner {
    pub source: Arc<dyn PrSource>,
    notices: Arc<dyn Notices>,
    clock: Clock,
    pub cancel: CancellationToken,
    state: Mutex<State>,
}

#[derive(Clone)]
pub struct PrSyncService {
    pub(super) inner: Arc<Inner>,
}

fn path_key(project_id: &str, repo: &str) -> String {
    serde_json::json!([project_id, repo]).to_string()
}

fn empty_snapshot(project_id: &str, repo: &str) -> GithubPrSnapshot {
    GithubPrSnapshot {
        project_id: project_id.to_string(),
        repo: repo.to_string(),
        revision: 0,
        status: GithubPrSyncStatus::Stale,
        updated_at: None,
        truncated: false,
        repository_url: None,
        viewer: None,
        retry_at: None,
        prs: Vec::new(),
    }
}

fn idle(status: &GithubPrSyncStatus) -> bool {
    matches!(
        status,
        GithubPrSyncStatus::Unavailable | GithubPrSyncStatus::Unauthenticated
    )
}

fn add<T: PartialEq>(list: &mut Vec<T>, value: T) {
    if !list.contains(&value) {
        list.push(value);
    }
}

impl Inner {
    pub(super) fn now(&self) -> i64 {
        (self.clock)()
    }

    pub(super) fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The reference of a path; its remote resolves in the background.
    fn bind(self: &Arc<Self>, state: &mut State, project_id: &str, repo: &str) -> String {
        let path = path_key(project_id, repo);
        let now = self.now();
        let resolve = match state.refs.get(&path) {
            None => true,
            Some(found) => {
                found.entry.is_some()
                    && !found.resolving
                    && now - found.resolved_at > RESOLVE_TTL_MS
            }
        };
        if resolve && !state.closed {
            let found = state.refs.entry(path.clone()).or_insert_with(|| PathRef {
                project_id: project_id.to_string(),
                repo: repo.to_string(),
                entry: None,
                ready: futures::future::ready(()).boxed().shared(),
                resolved_at: 0,
                resolving: false,
                branch: None,
                pending: Vec::new(),
            });
            found.resolving = true;
            let task = tokio::spawn(Arc::clone(self).attach(
                path.clone(),
                project_id.to_string(),
                repo.to_string(),
            ));
            found.ready = task.map(|_| ()).boxed().shared();
        }
        path
    }

    async fn attach(self: Arc<Self>, path: String, project_id: String, repo: String) {
        let key = self.source.remote_key(&project_id, &repo).await;
        let key = key.unwrap_or_else(|| format!("path:{path}"));
        let mut state = self.state();
        let (now, closed) = (self.now(), state.closed);
        let Some(found) = state.refs.get_mut(&path) else {
            return;
        };
        found.resolving = false;
        if closed {
            return;
        }
        found.resolved_at = now;
        self.move_to(&mut state, &path, &key);
        let pending = state
            .refs
            .get_mut(&path)
            .map(|found| std::mem::take(&mut found.pending))
            .unwrap_or_default();
        for action in pending {
            if let Some(key) = state.refs.get(&path).and_then(|found| found.entry.clone()) {
                action(&self, &mut state, &key);
            }
        }
    }

    /// Binds a path to the entry of `key`, leaving the previous one.
    pub(super) fn move_to(self: &Arc<Self>, state: &mut State, path: &str, key: &str) {
        let Some(found) = state.refs.get(path) else {
            return;
        };
        let old = found.entry.clone();
        if old.as_deref() == Some(key) {
            return;
        }
        if let Some(old) = &old
            && let Some(entry) = state.entries.get_mut(old)
        {
            entry.paths.retain(|other| other != path);
            if entry.paths.is_empty() {
                if let Some(timer) = entry.timer.take() {
                    timer.abort();
                }
                state.entries.remove(old);
            } else {
                self.retain(state, old);
                self.schedule(state, old);
            }
        }
        if !state.entries.contains_key(key) {
            state.next_id += 1;
            let entry = Entry {
                id: state.next_id,
                host: match key.starts_with("path:") {
                    true => String::new(),
                    false => key.split('/').next().unwrap_or(key).to_string(),
                },
                paths: Vec::new(),
                snapshot: empty_snapshot("", ""),
                etag: None,
                last_probe: None,
                branch_requests: Vec::new(),
                fingerprints: HashMap::new(),
                signal_at: None,
                awaiting: HashMap::new(),
                backoff_until: None,
                slot: None,
                poll_interval_ms: 0,
                timer: None,
                flight: None,
                requested: Vec::new(),
                checks: HashMap::new(),
            };
            state.entries.insert(key.to_string(), entry);
        }
        let Some(entry) = state.entries.get_mut(key) else {
            return;
        };
        add(&mut entry.paths, path.to_string());
        if let Some(found) = state.refs.get_mut(path) {
            found.entry = Some(key.to_string());
        }
        // The client holds a placeholder, or the old remote's pull requests:
        // have it read the shared snapshot.
        let entry = &state.entries[key];
        if entry.snapshot.revision > 0 || old.is_some() {
            let diff = PrDiff {
                changed: entry
                    .snapshot
                    .prs
                    .iter()
                    .map(|pr| pr.number.unsigned_abs())
                    .collect(),
                ..PrDiff::default()
            };
            self.publish_to(&state.refs[path], &entry.snapshot, &diff);
        }
    }

    /// Runs `action` once the path is bound; at once when it already is.
    fn when_bound(
        self: &Arc<Self>,
        state: &mut State,
        path: &str,
        action: impl FnOnce(&Arc<Self>, &mut State, &str) + Send + 'static,
    ) {
        let Some(found) = state.refs.get_mut(path) else {
            return;
        };
        match found.entry.clone() {
            Some(key) => action(self, state, &key),
            None => {
                let inner = Arc::clone(self);
                found
                    .pending
                    .push(Box::new(move |_, state, key| action(&inner, state, key)));
            }
        }
    }

    fn view(&self, state: &State, path: &str, project_id: &str, repo: &str) -> GithubPrSnapshot {
        let entry = state
            .refs
            .get(path)
            .and_then(|found| found.entry.as_ref())
            .and_then(|key| state.entries.get(key));
        let mut snapshot = entry.map_or_else(
            || empty_snapshot(project_id, repo),
            |entry| entry.snapshot.clone(),
        );
        snapshot.project_id = project_id.to_string();
        snapshot.repo = repo.to_string();
        snapshot
    }

    fn stale(&self, entry: &Entry) -> bool {
        entry.flight.is_none() && entry.last_probe.is_none_or(|at| self.now() - at > 60_000)
    }

    pub(super) fn signal_entry(self: &Arc<Self>, state: &mut State, key: &str) {
        if state.closed {
            return;
        }
        let now = self.now();
        if let Some(entry) = state.entries.get_mut(key) {
            entry.signal_at.get_or_insert(now);
            self.schedule(state, key);
        }
    }

    pub(super) fn blocked_until(&self, state: &State, key: &str) -> i64 {
        let Some(entry) = state.entries.get(key) else {
            return 0;
        };
        let shared = state
            .budgets
            .get(&entry.host)
            .filter(|_| !entry.host.is_empty())
            .map_or(0, |budget| budget.blocked_until(self.now()));
        entry.backoff_until.unwrap_or(0).max(shared)
    }

    /// The explicit watches of every path plus each path's reported branch.
    pub(super) fn demands(state: &State, key: &str) -> Vec<PrDemand> {
        let Some(entry) = state.entries.get(key) else {
            return Vec::new();
        };
        entry
            .paths
            .iter()
            .flat_map(|path| {
                let branch = state
                    .refs
                    .get(path)
                    .and_then(|found| found.branch.as_deref());
                with_branch_demand(state.watches.demands(path), branch)
            })
            .collect()
    }

    pub(super) fn policy(&self, state: &mut State, key: &str) -> Option<ProbePolicy> {
        let now = self.now();
        let entry = state.entries.get_mut(key)?;
        let prs = &entry.snapshot.prs;
        entry.awaiting.retain(|branch, since| {
            now - *since < AWAITING_MS
                && !prs
                    .iter()
                    .any(|pr| pr.head_ref_name == *branch && pr.state == "OPEN")
        });
        let demands = Self::demands(state, key);
        let blocked = self.blocked_until(state, key);
        let entry = &state.entries[key];
        let budget = state
            .budgets
            .get(&entry.host)
            .filter(|budget| !entry.host.is_empty() && budget.low(now))
            .and_then(|budget| Some((budget.remaining?, budget.limit?)));
        Some(next_pr_probe(&ProbeInput {
            now,
            last_probe: entry.last_probe,
            demands: &demands,
            prs: &entry.snapshot.prs,
            awaiting_since: entry.awaiting.values().min().copied(),
            signal_at: entry.signal_at,
            backoff_until: (blocked > 0).then_some(blocked),
            poll_interval_ms: entry.poll_interval_ms,
            budget,
        }))
    }

    /// The heads whose checks need probes.
    pub(super) fn unsettled(&self, state: &State, key: &str) -> Vec<String> {
        let Some(entry) = state.entries.get(key) else {
            return Vec::new();
        };
        let demands = Self::demands(state, key);
        let mut seen = HashSet::new();
        unsettled_prs(self.now(), &entry.snapshot.prs, &demands, |sha| {
            entry.checks.get(sha).map(|checks| checks.first_at)
        })
        .into_iter()
        .filter(|pr| seen.insert(pr.head_sha.as_str()))
        .map(|pr| pr.head_sha.clone())
        .collect()
    }

    pub(super) fn schedule(self: &Arc<Self>, state: &mut State, key: &str) {
        let closed = state.closed;
        let Some(entry) = state.entries.get_mut(key) else {
            return;
        };
        if let Some(timer) = entry.timer.take() {
            timer.abort();
        }
        if closed
            || entry.flight.is_some()
            || entry.paths.is_empty()
            || (idle(&entry.snapshot.status) && entry.signal_at.is_none())
        {
            return;
        }
        let Some(policy) = self.policy(state, key) else {
            return;
        };
        let pending = self.unsettled(state, key);
        let entry = &state.entries[key];
        let checks_at = pending
            .iter()
            .map(|sha| entry.checks.get(sha).map_or(0, |c| c.at) + policy.checks_interval)
            .min();
        let Some(at) = policy.repo_at.into_iter().chain(checks_at).min() else {
            return;
        };
        let at = at.max(self.blocked_until(state, key));
        self.arm(state, key, at);
    }

    fn arm(self: &Arc<Self>, state: &mut State, key: &str, at: i64) {
        let delay = Duration::from_millis((at - self.now()).max(0) as u64);
        let Some(entry) = state.entries.get_mut(key) else {
            return;
        };
        let (inner, key, id) = (Arc::clone(self), key.to_string(), entry.id);
        let timer = tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            let mut state = inner.state();
            if state.entries.get(&key).is_some_and(|entry| entry.id == id) {
                inner.run(&mut state, &key, false);
            }
        });
        if let Some(old) = entry.timer.replace(timer.abort_handle()) {
            old.abort();
        }
    }

    /// Starts a probe cycle, or joins the one in flight.
    fn run(self: &Arc<Self>, state: &mut State, key: &str, force: bool) -> Option<Done> {
        if let Some(flight) = &state.entries.get(key)?.flight {
            return Some(flight.clone());
        }
        let now = self.now();
        if state.closed || self.blocked_until(state, key) > now {
            return None;
        }
        let entry = state.entries.get_mut(key)?;
        if !force && !entry.host.is_empty() {
            // Stagger the probe cycles of the host's repositories.
            if entry.slot.is_none() {
                let budget = state.budgets.entry(entry.host.clone()).or_default();
                let slot = budget.reserve(now);
                if slot > now {
                    entry.slot = Some(slot);
                }
            }
            if let Some(slot) = entry.slot.filter(|slot| *slot > now) {
                self.arm(state, key, slot);
                return None;
            }
            entry.slot = None;
        }
        let (inner, owned, id) = (Arc::clone(self), key.to_string(), entry.id);
        let task = tokio::spawn(async move {
            inner.fetch(&owned, id, force).await;
            let mut state = inner.state();
            if let Some(entry) = state.entries.get_mut(&owned).filter(|entry| entry.id == id) {
                entry.flight = None;
                inner.schedule(&mut state, &owned);
            }
        });
        let flight = task.map(|_| ()).boxed().shared();
        entry.flight = Some(flight.clone());
        Some(flight)
    }

    pub(super) fn retain(&self, state: &mut State, key: &str) {
        if let Some(entry) = state.entries.get(key) {
            let snapshot = entry.snapshot.clone();
            self.publish(state, key, snapshot);
        }
    }

    /// Replaces the shared snapshot and tells the paths what changed.
    pub(super) fn publish(&self, state: &mut State, key: &str, mut snapshot: GithubPrSnapshot) {
        snapshot.prs = retain_prs(&snapshot.prs, &Self::demands(state, key));
        let Some(entry) = state.entries.get_mut(key) else {
            return;
        };
        let shas: HashSet<&str> = snapshot.prs.iter().map(|pr| pr.head_sha.as_str()).collect();
        entry.checks.retain(|sha, _| shas.contains(sha.as_str()));
        let diff = diff_prs(&entry.snapshot.prs, &snapshot.prs);
        let comparable = |snapshot: &GithubPrSnapshot| GithubPrSnapshot {
            updated_at: None,
            revision: 0,
            ..snapshot.clone()
        };
        let same = comparable(&entry.snapshot) == comparable(&snapshot);
        snapshot.revision = entry.snapshot.revision + u64::from(!same);
        entry.snapshot = snapshot;
        if same {
            return;
        }
        // Paths with demand are told; without any demand, every path is.
        let watched: Vec<&String> = entry
            .paths
            .iter()
            .filter(|path| !state.watches.demands(path).is_empty())
            .collect();
        let told = if watched.is_empty() {
            entry.paths.iter().collect()
        } else {
            watched
        };
        for path in told {
            if let Some(found) = state.refs.get(path) {
                self.publish_to(found, &entry.snapshot, &diff);
            }
        }
    }

    fn publish_to(&self, found: &PathRef, snapshot: &GithubPrSnapshot, diff: &PrDiff) {
        let notice = GithubPrChangedNotice {
            project_id: found.project_id.clone(),
            repo: found.repo.clone(),
            revision: snapshot.revision,
            changed: diff.changed.clone(),
            removed: diff.removed.clone(),
            checks_changed: diff.checks_changed.clone(),
            status: snapshot.status,
        };
        if let Ok(data) = serde_json::to_value(notice) {
            self.notices.publish("github.pr.changed", data);
        }
    }
}

impl PrSyncService {
    pub fn new(source: Arc<dyn PrSource>, notices: Arc<dyn Notices>) -> Self {
        let clock: Clock = Arc::new(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_millis() as i64)
        });
        Self::with_clock(source, notices, clock)
    }

    pub fn with_clock(source: Arc<dyn PrSource>, notices: Arc<dyn Notices>, clock: Clock) -> Self {
        Self {
            inner: Arc::new(Inner {
                source,
                notices,
                clock,
                cancel: CancellationToken::new(),
                state: Mutex::default(),
            }),
        }
    }

    /// What is known now; an old snapshot is revalidated quietly.
    pub fn snapshot(&self, project_id: &str, repo: &str) -> GithubPrSnapshot {
        let inner = &self.inner;
        let mut state = inner.state();
        let path = inner.bind(&mut state, project_id, repo);
        inner.when_bound(&mut state, &path, |inner, state, key| {
            if state.entries.get(key).is_some_and(|e| inner.stale(e)) {
                inner.signal_entry(state, key);
            }
        });
        inner.view(&state, &path, project_id, repo)
    }

    pub fn cached_open_prs(&self, project_id: &str, repo: &str, refresh: bool) -> CachedOpenPrs {
        let mut snapshot = self.snapshot(project_id, repo);
        if refresh {
            self.signal(project_id, repo, None);
        }
        let inner = &self.inner;
        let mut state = inner.state();
        let path = inner.bind(&mut state, project_id, repo);
        let refreshing = state
            .refs
            .get(&path)
            .and_then(|found| state.entries.get(found.entry.as_ref()?))
            .is_some_and(|entry| entry.flight.is_some() || entry.signal_at.is_some());
        snapshot.prs.retain(|pr| pr.state == "OPEN");
        let (status, failure_code) = match snapshot.status {
            GithubPrSyncStatus::Fresh => ("fresh", None),
            GithubPrSyncStatus::Unauthenticated => ("unavailable", Some("GH_AUTH_REQUIRED")),
            GithubPrSyncStatus::Unavailable => ("unavailable", Some("GH_NO_GITHUB_REMOTE")),
            _ => ("stale", None),
        };
        CachedOpenPrs {
            snapshot,
            status,
            refreshing,
            failure_code,
        }
    }

    /// Sets what a connection watches of a path. Returns the revision it has.
    pub fn sync(&self, owner: &str, request: GithubPrWatchSyncParams) -> u64 {
        let inner = &self.inner;
        let mut state = inner.state();
        let path = inner.bind(&mut state, &request.project_id, &request.repo);
        let previous = state.watches.get(owner, &path).cloned();
        let number = |number: &u64| i64::try_from(*number).unwrap_or(i64::MAX);
        let demand = PrDemand {
            visible: request.visible,
            list: request.list,
            prs: request.prs.iter().map(number).collect(),
            branch: request.branch,
            active_pr: request.active_pr.as_ref().map(number),
        };
        state.watches.sync(owner, &path, demand.clone());
        inner.when_bound(&mut state, &path, move |inner, state, key| {
            let Some(entry) = state.entries.get(key) else {
                return;
            };
            if previous.is_none() && idle(&entry.snapshot.status) && entry.signal_at.is_none() {
                let mut snapshot = entry.snapshot.clone();
                snapshot.status = GithubPrSyncStatus::Stale;
                inner.publish(state, key, snapshot);
            }
            let Some(entry) = state.entries.get_mut(key) else {
                return;
            };
            if let Some(branch) = &demand.branch
                && previous.as_ref().and_then(|p| p.branch.as_ref()) != Some(branch)
            {
                add(&mut entry.branch_requests, branch.clone());
            }
            for number in demand.prs.iter().chain(&demand.active_pr) {
                if !entry.snapshot.prs.iter().any(|pr| pr.number == *number) {
                    add(&mut entry.requested, *number);
                }
            }
            inner.retain(state, key);
            let Some(entry) = state.entries.get(key) else {
                return;
            };
            if !entry.branch_requests.is_empty()
                || !entry.requested.is_empty()
                || inner.stale(entry)
                || entry.last_probe.is_some_and(|at| inner.now() - at > 60_000)
            {
                inner.signal_entry(state, key);
            } else {
                inner.schedule(state, key);
            }
        });
        Self::revision(&state, &path)
    }

    fn revision(state: &State, path: &str) -> u64 {
        state
            .refs
            .get(path)
            .and_then(|found| state.entries.get(found.entry.as_ref()?))
            .map_or(0, |entry| entry.snapshot.revision)
    }

    pub fn clear(&self, owner: &str, project_id: &str, repo: &str) -> u64 {
        let inner = &self.inner;
        let mut state = inner.state();
        let path = path_key(project_id, repo);
        state.watches.clear(owner, Some(&path));
        if let Some(key) = state.refs.get(&path).and_then(|found| found.entry.clone()) {
            inner.retain(&mut state, &key);
            inner.schedule(&mut state, &key);
        }
        Self::revision(&state, &path)
    }

    /// A connection closed.
    pub fn release_owner(&self, owner: &str) {
        let inner = &self.inner;
        let mut state = inner.state();
        state.watches.clear(owner, None);
        let keys: Vec<String> = state.entries.keys().cloned().collect();
        for key in keys {
            inner.retain(&mut state, &key);
            inner.schedule(&mut state, &key);
        }
    }

    /// A worktree's current branch, so its pull request is tracked without the
    /// client relaying branch names.
    pub fn branch_changed(&self, change: BranchChange) {
        let inner = &self.inner;
        let mut state = inner.state();
        if state.closed {
            return;
        }
        let path = inner.bind(&mut state, &change.project_id, &change.repo);
        let branch = change.branch.filter(|_| !change.detached);
        if let Some(found) = state.refs.get_mut(&path) {
            found.branch.clone_from(&branch);
        }
        let previous = change.previous;
        inner.when_bound(&mut state, &path, move |inner, state, key| {
            let switched = branch.as_ref().filter(|_| {
                previous
                    .as_ref()
                    .is_some_and(|previous| *previous != branch)
            });
            match switched {
                // The new branch's pull request may not be known yet.
                Some(branch) => {
                    if let Some(entry) = state.entries.get_mut(key) {
                        add(&mut entry.branch_requests, branch.clone());
                    }
                    inner.retain(state, key);
                    inner.signal_entry(state, key);
                }
                None => {
                    inner.retain(state, key);
                    inner.schedule(state, key);
                }
            }
        });
    }

    /// A push of `branch`: its pull request may appear soon.
    pub fn expect(&self, project_id: &str, repo: &str, branch: &str) {
        let inner = &self.inner;
        let mut state = inner.state();
        let path = inner.bind(&mut state, project_id, repo);
        let branch = branch.to_string();
        inner.when_bound(&mut state, &path, move |inner, state, key| {
            let now = inner.now();
            if let Some(entry) = state.entries.get_mut(key)
                && !entry
                    .snapshot
                    .prs
                    .iter()
                    .any(|pr| pr.head_ref_name == branch && pr.state == "OPEN")
            {
                entry.awaiting.insert(branch, now);
            }
            inner.signal_entry(state, key);
        });
    }

    /// Something happened that may have changed the path's pull requests.
    pub fn signal(&self, project_id: &str, repo: &str, number: Option<i64>) {
        let inner = &self.inner;
        let mut state = inner.state();
        if state.closed {
            return;
        }
        let path = inner.bind(&mut state, project_id, repo);
        inner.when_bound(&mut state, &path, move |inner, state, key| {
            if let Some(entry) = state.entries.get_mut(key)
                && let Some(number) = number
            {
                add(&mut entry.requested, number);
            }
            inner.signal_entry(state, key);
        });
    }

    /// A merge made here: shown at once, then confirmed by a probe.
    pub fn merged(&self, project_id: &str, repo: &str, number: i64) {
        let inner = &self.inner;
        let mut state = inner.state();
        let path = inner.bind(&mut state, project_id, repo);
        inner.when_bound(&mut state, &path, move |inner, state, key| {
            let Some(entry) = state.entries.get(key) else {
                return;
            };
            let mut snapshot = entry.snapshot.clone();
            let now = nerve_compat::date::to_iso_string(inner.now()).unwrap_or_default();
            for pr in snapshot.prs.iter_mut().filter(|pr| pr.number == number) {
                pr.state = "MERGED".to_string();
                pr.updated_at.clone_from(&now);
            }
            inner.publish(state, key, snapshot);
            if let Some(entry) = state.entries.get_mut(key) {
                add(&mut entry.requested, number);
            }
            inner.signal_entry(state, key);
        });
    }

    /// Probes now, unless the host or the repository is backing off.
    pub async fn refresh(
        &self,
        project_id: &str,
        repo: &str,
        number: Option<i64>,
    ) -> GithubPrSnapshot {
        let inner = &self.inner;
        let (path, ready) = {
            let mut state = inner.state();
            let path = inner.bind(&mut state, project_id, repo);
            let ready = state.refs.get(&path).map(|found| found.ready.clone());
            (path, ready)
        };
        if let Some(ready) = ready {
            ready.await;
        }
        // A remote change found by the probe moves the path; probe its new entry too.
        for _ in 0..2 {
            let (key, flight) = {
                let mut state = inner.state();
                let Some(key) = state.refs.get(&path).and_then(|found| found.entry.clone()) else {
                    break;
                };
                if state.closed {
                    break;
                }
                let now = inner.now();
                let Some(entry) = state.entries.get_mut(&key) else {
                    break;
                };
                if let Some(number) = number {
                    add(&mut entry.requested, number);
                }
                entry.signal_at = Some(now - 2_000);
                let flight = match inner.blocked_until(&state, &key) <= now {
                    true => inner.run(&mut state, &key, true),
                    false => None,
                };
                (key, flight)
            };
            if let Some(flight) = flight {
                flight.await;
            }
            let mut state = inner.state();
            inner.schedule(&mut state, &key);
            if state.refs.get(&path).and_then(|f| f.entry.as_ref()) == Some(&key) {
                break;
            }
        }
        inner.view(&inner.state(), &path, project_id, repo)
    }

    pub async fn close(&self) {
        let flights: Vec<Done> = {
            let mut state = self.inner.state();
            state.closed = true;
            self.inner.cancel.cancel();
            state
                .entries
                .values_mut()
                .filter_map(|entry| {
                    if let Some(timer) = entry.timer.take() {
                        timer.abort();
                    }
                    entry.flight.clone()
                })
                .collect()
        };
        futures::future::join_all(flights).await;
        let mut state = self.inner.state();
        state.entries.clear();
        state.refs.clear();
        state.watches = WatchRegistry::default();
    }
}
