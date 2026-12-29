//! Who looks at which path, the shared state of each remote, and the client API.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures::future::{BoxFuture, FutureExt, Shared};
use nerve_contracts::{
    GithubIssue, GithubIssueChangedNotice, GithubIssueSnapshot, GithubPrSyncStatus as Status,
};
use nerve_git::cli::GitError;
use tokio::task::AbortHandle;
use tokio_util::sync::CancellationToken;

use super::source::IssueSource;
use crate::git::pr_sync::{Clock, system_clock};
use crate::git::{Error, PrAvailability};
use crate::github::api::{ApiFailure, Probe};
use crate::github::budget::Budgets;
use crate::ports::Notices;

/// A list that is read is checked when it is older, and polled this often while
/// somebody looks.
const INTERVAL_MS: i64 = 60_000;
const RETRY_MS: i64 = 60_000;
/// GitHub lists a new issue a moment after it was created.
const SIGNAL_DELAY: Duration = Duration::from_secs(2);

type Done = Shared<BoxFuture<'static, ()>>;

/// The open issues of a path for the `@` suggestions.
#[derive(Clone, Debug)]
pub struct Suggested {
    pub issues: Vec<GithubIssue>,
    pub updated_at: Option<String>,
    pub fresh: bool,
    pub unavailable: bool,
    pub refreshing: bool,
    pub failure_code: Option<&'static str>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Check {
    /// Only when the list is old.
    Stale,
    Now,
    /// Now, and read the list even when GitHub reports no change.
    Forced,
}

struct Entry {
    host: String,
    paths: Vec<String>,
    /// Shared; the project and path are filled in per path.
    snapshot: GithubIssueSnapshot,
    etag: Option<String>,
    checked_at: Option<i64>,
    /// After failures other than rate limits, which are in the host's budget.
    backoff_until: i64,
    poll_interval_ms: i64,
    flight: Option<Done>,
    timer: Option<AbortHandle>,
}

struct PathRef {
    project_id: String,
    repo: String,
    /// The key of its entry, once the remote was read.
    entry: Option<String>,
    /// Checks that did not reach the entry yet.
    starting: usize,
}

#[derive(Default)]
struct State {
    /// By remote. Kept without paths too: a list is small and may be asked for again.
    entries: HashMap<String, Entry>,
    paths: HashMap<String, PathRef>,
    /// The paths each connection looks at.
    watches: HashMap<String, HashSet<String>>,
    closed: bool,
}

struct Inner {
    source: Arc<dyn IssueSource>,
    notices: Arc<dyn Notices>,
    budgets: Budgets,
    clock: Clock,
    cancel: CancellationToken,
    state: Mutex<State>,
}

#[derive(Clone)]
pub struct IssueSync {
    inner: Arc<Inner>,
}

fn path_key(project_id: &str, repo: &str) -> String {
    serde_json::json!([project_id, repo]).to_string()
}

fn empty_snapshot() -> GithubIssueSnapshot {
    GithubIssueSnapshot {
        project_id: String::new(),
        repo: String::new(),
        revision: 0,
        status: Status::Stale,
        updated_at: None,
        truncated: false,
        disabled: false,
        repository_url: None,
        viewer: None,
        retry_at: None,
        issues: Vec::new(),
    }
}

impl State {
    fn entry_of(&self, path: &str) -> Option<&Entry> {
        self.entries.get(self.paths.get(path)?.entry.as_ref()?)
    }

    fn watched(&self, path: &str) -> bool {
        self.watches.values().any(|paths| paths.contains(path))
    }

    fn view(&self, path: &str, project_id: &str, repo: &str) -> GithubIssueSnapshot {
        let found = self.entry_of(path).map(|entry| entry.snapshot.clone());
        GithubIssueSnapshot {
            project_id: project_id.to_string(),
            repo: repo.to_string(),
            ..found.unwrap_or_else(empty_snapshot)
        }
    }
}

impl Inner {
    fn now(&self) -> i64 {
        (self.clock)()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn stale(&self, entry: &Entry) -> bool {
        entry
            .checked_at
            .is_none_or(|at| self.now() - at >= INTERVAL_MS)
    }

    /// Checks a path in the background; it counts as refreshing from now on.
    fn spawn(self: &Arc<Self>, state: &mut State, path: &str, check: Check) -> Option<Done> {
        if state.closed {
            return None;
        }
        state.paths.get_mut(path)?.starting += 1;
        let (inner, path) = (Arc::clone(self), path.to_string());
        let task = tokio::spawn(async move {
            let flight = inner.start(&path, check).await;
            if let Some(flight) = flight {
                flight.await;
            }
        });
        Some(task.map(|_| ()).boxed().shared())
    }

    /// Reads the path's remote, then starts a cycle of its entry or joins it.
    async fn start(self: &Arc<Self>, path: &str, check: Check) -> Option<Done> {
        let (project_id, repo) = {
            let state = self.state();
            let found = state.paths.get(path)?;
            (found.project_id.clone(), found.repo.clone())
        };
        let key = self.source.remote_key(&project_id, &repo).await;
        let key = key.unwrap_or_else(|| format!("path:{path}"));
        let mut state = self.state();
        state.paths.get_mut(path)?.starting -= 1;
        if state.closed {
            return None;
        }
        self.bind(&mut state, path, &key);
        let now = self.now();
        let entry = state.entries.get_mut(&key)?;
        if let Some(flight) = &entry.flight {
            return Some(flight.clone());
        }
        let fresh = check == Check::Stale && !self.stale(entry);
        if fresh || (entry.backoff_until > now && check != Check::Forced) {
            // The timer that asked may have been a little early.
            self.schedule(&mut state, &key);
            return None;
        }
        let limited = self.budgets.with(&entry.host, |b| b.blocked_until(now));
        if let Some(until) = limited.filter(|until| *until > now) {
            let mut snapshot = entry.snapshot.clone();
            snapshot.status = Status::RateLimited;
            snapshot.retry_at = nerve_compat::date::to_iso_string(until);
            self.publish(&mut state, &key, snapshot);
            self.schedule(&mut state, &key);
            return None;
        }
        let (inner, owned) = (Arc::clone(self), key.clone());
        let task = tokio::spawn(async move {
            let result = inner.cycle(&owned, check == Check::Forced).await;
            let mut state = inner.state();
            if let Some(entry) = state.entries.get_mut(&owned) {
                entry.flight = None;
                entry.checked_at = Some(inner.now());
            }
            if let Err(failure) = result {
                inner.failed(&mut state, &owned, &failure);
            }
            inner.schedule(&mut state, &owned);
        });
        let flight = task.map(|_| ()).boxed().shared();
        entry.flight = Some(flight.clone());
        Some(flight)
    }

    /// Puts a path under the entry of `key`; its remote may have changed.
    fn bind(self: &Arc<Self>, state: &mut State, path: &str, key: &str) {
        let Some(found) = state.paths.get_mut(path) else {
            return;
        };
        let old = found.entry.replace(key.to_string());
        if old.as_deref() == Some(key) {
            return;
        }
        if let Some(old) = &old {
            if let Some(entry) = state.entries.get_mut(old) {
                entry.paths.retain(|other| other != path);
            }
            self.schedule(state, old);
        }
        let entry = state.entries.entry(key.to_string()).or_insert_with(|| {
            let host = match key.starts_with("path:") {
                true => "",
                false => key.split('/').next().unwrap_or(key),
            };
            Entry {
                host: host.to_string(),
                paths: Vec::new(),
                snapshot: empty_snapshot(),
                etag: None,
                checked_at: None,
                backoff_until: 0,
                poll_interval_ms: 0,
                flight: None,
                timer: None,
            }
        });
        entry.paths.push(path.to_string());
        // The client holds a placeholder, or the old remote's issues.
        if entry.snapshot.revision > 0 || old.is_some() {
            let changed = entry.snapshot.issues.iter().map(|i| i.number).collect();
            self.notify(&state.paths[path], &entry.snapshot, changed, Vec::new());
        }
    }

    /// Polls the entry while somebody looks at one of its paths.
    fn schedule(self: &Arc<Self>, state: &mut State, key: &str) {
        let closed = state.closed;
        let watched = |state: &State| {
            let paths = &state.entries.get(key)?.paths;
            paths.iter().find(|path| state.watched(path)).cloned()
        };
        let watched = watched(state);
        let now = self.now();
        let Some(entry) = state.entries.get_mut(key) else {
            return;
        };
        if let Some(timer) = entry.timer.take() {
            timer.abort();
        }
        let idle = matches!(
            entry.snapshot.status,
            Status::Unavailable | Status::Unauthenticated
        );
        let Some(path) = watched.filter(|_| !closed && !idle && entry.flight.is_none()) else {
            return;
        };
        let (blocked, low) = self
            .budgets
            .with(&entry.host, |b| (b.blocked_until(now), b.low(now)))
            .unwrap_or_default();
        let interval = entry.poll_interval_ms.max(INTERVAL_MS) * if low { 4 } else { 1 };
        let at = entry.checked_at.map_or(now, |at| at + interval);
        let at = at.max(blocked).max(entry.backoff_until);
        let delay = Duration::from_millis((at - now).max(0).unsigned_abs());
        let inner = Arc::clone(self);
        let timer = tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            // On its own: the cycle replaces this timer.
            inner.spawn(&mut inner.state(), &path, Check::Stale);
        });
        entry.timer = Some(timer.abort_handle());
    }

    async fn cycle(&self, key: &str, forced: bool) -> Result<(), ApiFailure> {
        let Some((project_id, repo, etag)) = self.representative(key) else {
            return Ok(());
        };
        let cancel = || self.cancel.clone();
        let (availability, url) = self
            .source
            .availability(cancel(), &project_id, &repo)
            .await?;
        self.update(key, |snapshot| snapshot.repository_url = url);
        if availability != PrAvailability::Ready {
            self.update(key, |snapshot| {
                snapshot.retry_at = None;
                snapshot.status = match availability {
                    PrAvailability::Unauthenticated => Status::Unauthenticated,
                    _ => Status::Unavailable,
                };
            });
            return Ok(());
        }
        let etag = etag.filter(|_| !forced);
        let probe = self.source.probe(cancel(), &project_id, &repo, etag).await;
        let (etag, headers) = match probe? {
            Probe::NotModified { headers } => (None, headers),
            Probe::Changed { etag, headers, .. } => (Some(etag), headers),
        };
        let now = self.now();
        let low = {
            let mut state = self.state();
            let Some(entry) = state.entries.get_mut(key) else {
                return Ok(());
            };
            let interval = headers.get("x-poll-interval");
            let interval = interval.and_then(|v| v.to_str().ok()?.trim().parse::<i64>().ok());
            entry.poll_interval_ms = interval.unwrap_or(0).saturating_mul(1000);
            self.budgets.with(&entry.host, |budget| {
                budget.observe(&headers);
                budget.succeeded();
                budget.low(now)
            })
        };
        let list = match etag {
            None => None,
            Some(etag) => {
                let list = self.source.open_issues(cancel(), &project_id, &repo);
                let list = list.await?;
                // Kept only now, so that a failed read is tried again.
                if let Some(entry) = self.state().entries.get_mut(key) {
                    entry.etag = etag;
                }
                Some(list)
            }
        };
        if let Some(entry) = self.state().entries.get_mut(key) {
            entry.backoff_until = 0;
        }
        self.update(key, |snapshot| {
            snapshot.status = match low {
                Some(true) => Status::RateLimited,
                _ => Status::Fresh,
            };
            snapshot.retry_at = None;
            snapshot.updated_at = nerve_compat::date::to_iso_string(now);
            if let Some(list) = list {
                snapshot.issues = list.issues;
                snapshot.viewer = Some(list.viewer);
                snapshot.truncated = list.truncated;
                snapshot.disabled = list.disabled;
            }
        });
        Ok(())
    }

    /// The path a cycle reads through, and the tag of the last read.
    fn representative(&self, key: &str) -> Option<(String, String, Option<String>)> {
        let state = self.state();
        let entry = state.entries.get(key)?;
        let paths = &entry.paths;
        let path = paths.iter().find(|path| state.watched(path));
        let found = state.paths.get(path.or_else(|| paths.first())?)?;
        Some((
            found.project_id.clone(),
            found.repo.clone(),
            entry.etag.clone(),
        ))
    }

    fn failed(&self, state: &mut State, key: &str, failure: &ApiFailure) {
        if self.cancel.is_cancelled() {
            return;
        }
        let now = self.now();
        let Some(entry) = state.entries.get_mut(key) else {
            return;
        };
        let mut snapshot = entry.snapshot.clone();
        let code = match &failure.error {
            Error::Git(GitError::Workflow(error)) => error.code.as_str(),
            _ => "",
        };
        snapshot.retry_at = None;
        if let Some(headers) = &failure.rate_limit {
            snapshot.status = Status::RateLimited;
            let until = self.budgets.with(&entry.host, |b| b.limited(now, headers));
            snapshot.retry_at = until.and_then(nerve_compat::date::to_iso_string);
        } else {
            snapshot.status = match code {
                "GH_AUTH_REQUIRED" => Status::Unauthenticated,
                "GH_CLI_UNAVAILABLE" | "GH_NO_GITHUB_REMOTE" | "GH_NO_REMOTE" => {
                    Status::Unavailable
                }
                _ => {
                    entry.backoff_until = now + RETRY_MS;
                    snapshot.retry_at = nerve_compat::date::to_iso_string(now + RETRY_MS);
                    Status::Error
                }
            };
        }
        self.publish(state, key, snapshot);
    }

    fn update(&self, key: &str, change: impl FnOnce(&mut GithubIssueSnapshot)) {
        let mut state = self.state();
        if let Some(entry) = state.entries.get(key) {
            let mut snapshot = entry.snapshot.clone();
            change(&mut snapshot);
            self.publish(&mut state, key, snapshot);
        }
    }

    /// Replaces the shared snapshot and tells its paths what changed.
    fn publish(&self, state: &mut State, key: &str, mut snapshot: GithubIssueSnapshot) {
        let Some(entry) = state.entries.get_mut(key) else {
            return;
        };
        let old = &entry.snapshot;
        // A first answer is news even when it is empty.
        let same = (snapshot.updated_at.is_some() == old.updated_at.is_some())
            && GithubIssueSnapshot {
                updated_at: old.updated_at.clone(),
                ..snapshot.clone()
            } == *old;
        if same {
            entry.snapshot = snapshot;
            return;
        }
        let before: HashMap<u64, &GithubIssue> = old
            .issues
            .iter()
            .map(|issue| (issue.number, issue))
            .collect();
        let after: HashSet<u64> = snapshot.issues.iter().map(|issue| issue.number).collect();
        let changed: Vec<u64> = snapshot
            .issues
            .iter()
            .filter(|issue| before.get(&issue.number) != Some(issue))
            .map(|issue| issue.number)
            .collect();
        let removed = old.issues.iter().map(|issue| issue.number);
        let removed: Vec<u64> = removed.filter(|number| !after.contains(number)).collect();
        snapshot.revision = old.revision + 1;
        entry.snapshot = snapshot;
        for path in &entry.paths {
            if let Some(found) = state.paths.get(path) {
                self.notify(found, &entry.snapshot, changed.clone(), removed.clone());
            }
        }
    }

    fn notify(
        &self,
        path: &PathRef,
        snapshot: &GithubIssueSnapshot,
        changed: Vec<u64>,
        removed: Vec<u64>,
    ) {
        let notice = GithubIssueChangedNotice {
            project_id: path.project_id.clone(),
            repo: path.repo.clone(),
            revision: snapshot.revision,
            changed,
            removed,
            status: snapshot.status,
        };
        if let Ok(data) = serde_json::to_value(notice) {
            self.notices.publish("github.issue.changed", data);
        }
    }

    /// The path, known from now on, checked when its list is old.
    fn touch(self: &Arc<Self>, state: &mut State, project_id: &str, repo: &str) -> String {
        let path = path_key(project_id, repo);
        let found = state.paths.entry(path.clone()).or_insert_with(|| PathRef {
            project_id: project_id.to_string(),
            repo: repo.to_string(),
            entry: None,
            starting: 0,
        });
        let busy = found.starting > 0;
        let old = state
            .entry_of(&path)
            .is_none_or(|entry| entry.flight.is_none() && self.stale(entry));
        if old && !busy {
            self.spawn(state, &path, Check::Stale);
        }
        path
    }
}

impl IssueSync {
    pub fn new(source: Arc<dyn IssueSource>, notices: Arc<dyn Notices>, budgets: Budgets) -> Self {
        Self::with_clock(source, notices, budgets, system_clock())
    }

    pub fn with_clock(
        source: Arc<dyn IssueSource>,
        notices: Arc<dyn Notices>,
        budgets: Budgets,
        clock: Clock,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                source,
                notices,
                budgets,
                clock,
                cancel: CancellationToken::new(),
                state: Mutex::default(),
            }),
        }
    }

    /// What is known now; an old list is checked in the background.
    pub fn snapshot(&self, project_id: &str, repo: &str) -> GithubIssueSnapshot {
        let mut state = self.inner.state();
        let path = self.inner.touch(&mut state, project_id, repo);
        state.view(&path, project_id, repo)
    }

    /// The same list as [`Self::snapshot`]; never keeps polling.
    pub fn suggested(&self, project_id: &str, repo: &str) -> Suggested {
        let mut state = self.inner.state();
        let path = self.inner.touch(&mut state, project_id, repo);
        let refreshing = state.paths[&path].starting > 0
            || state.entry_of(&path).is_some_and(|e| e.flight.is_some());
        let snapshot = state.view(&path, project_id, repo);
        let failure_code = match snapshot.status {
            Status::Unauthenticated => Some("GH_AUTH_REQUIRED"),
            Status::Unavailable => Some("GH_NO_GITHUB_REMOTE"),
            _ => None,
        };
        Suggested {
            issues: snapshot.issues,
            updated_at: snapshot.updated_at,
            fresh: snapshot.status == Status::Fresh,
            unavailable: failure_code.is_some(),
            refreshing,
            failure_code,
        }
    }

    /// A connection looks at a path. Returns the revision it has.
    pub fn watch(&self, owner: &str, project_id: &str, repo: &str) -> u64 {
        let inner = &self.inner;
        let mut state = inner.state();
        let path = inner.touch(&mut state, project_id, repo);
        let watches = state.watches.entry(owner.to_string()).or_default();
        watches.insert(path.clone());
        if let Some(key) = state.paths[&path].entry.clone() {
            inner.schedule(&mut state, &key);
        }
        state.entry_of(&path).map_or(0, |e| e.snapshot.revision)
    }

    pub fn clear(&self, owner: &str, project_id: &str, repo: &str) -> u64 {
        let inner = &self.inner;
        let mut state = inner.state();
        let path = path_key(project_id, repo);
        if let Some(watches) = state.watches.get_mut(owner) {
            watches.remove(&path);
        }
        if let Some(key) = state.paths.get(&path).and_then(|p| p.entry.clone()) {
            inner.schedule(&mut state, &key);
        }
        state.entry_of(&path).map_or(0, |e| e.snapshot.revision)
    }

    /// A connection closed.
    pub fn release_owner(&self, owner: &str) {
        let inner = &self.inner;
        let mut state = inner.state();
        for path in state.watches.remove(owner).unwrap_or_default() {
            if let Some(key) = state.paths.get(&path).and_then(|p| p.entry.clone()) {
                inner.schedule(&mut state, &key);
            }
        }
    }

    /// An issue was created here: look again soon, if the list is in use.
    pub fn signal(&self, project_id: &str, repo: &str) {
        let (inner, path) = (Arc::clone(&self.inner), path_key(project_id, repo));
        if inner.state().entry_of(&path).is_none() {
            return;
        }
        tokio::spawn(async move {
            tokio::select! {
                () = inner.cancel.cancelled() => {}
                () = tokio::time::sleep(SIGNAL_DELAY) => {
                    inner.spawn(&mut inner.state(), &path, Check::Now);
                }
            }
        });
    }

    /// Reads now, unless the host's rate limit is spent.
    pub async fn refresh(&self, project_id: &str, repo: &str) -> GithubIssueSnapshot {
        let (path, done) = {
            let mut state = self.inner.state();
            let path = path_key(project_id, repo);
            state.paths.entry(path.clone()).or_insert_with(|| PathRef {
                project_id: project_id.to_string(),
                repo: repo.to_string(),
                entry: None,
                starting: 0,
            });
            let done = self.inner.spawn(&mut state, &path, Check::Forced);
            (path, done)
        };
        if let Some(done) = done {
            done.await;
        }
        self.inner.state().view(&path, project_id, repo)
    }

    pub async fn close(&self) {
        let flights: Vec<Done> = {
            let mut state = self.inner.state();
            state.closed = true;
            self.inner.cancel.cancel();
            let entries = state.entries.values_mut();
            entries
                .filter_map(|entry| {
                    if let Some(timer) = entry.timer.take() {
                        timer.abort();
                    }
                    entry.flight.clone()
                })
                .collect()
        };
        futures::future::join_all(flights).await;
        *self.inner.state() = State {
            closed: true,
            ..State::default()
        };
    }
}
