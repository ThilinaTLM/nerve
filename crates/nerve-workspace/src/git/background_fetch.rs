//! A quiet `git fetch` for repositories with a remote in visible projects: one at
//! a time for the whole daemon, once per group of worktrees.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use nerve_git::lanes::GitCtx;
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep};
use tokio_util::sync::CancellationToken;

use super::{BackgroundFetch, Error, GitService};

/// A repository group is fetched every 5 to 10 minutes.
const MIN_MS: u64 = 5 * 60_000;
const MAX_MS: u64 = 10 * 60_000;
/// Failures double the interval up to this.
const BACKOFF_CAP_MS: u64 = 60 * 60_000;
/// Between two fetches.
const GAP_MS: u64 = 5_000;
const BUSY_RETRY_MS: u64 = 30_000;
/// Visibility changes are not pushed: plans again at least this often.
const REPLAN_MS: u64 = 30_000;

/// A worktree or clone that could fetch for its group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchCandidate {
    pub project_id: String,
    pub repo: String,
    /// The same for all worktrees of one repository.
    pub group: String,
    pub primary: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct GroupState {
    next_at: u64,
    failures: u32,
}

fn spread(random: f64, over: u64) -> u64 {
    let random = if random.is_finite() {
        random.clamp(0.0, 0.999_999)
    } else {
        0.0
    };
    (random * over as f64) as u64
}

fn interval(random: f64) -> u64 {
    MIN_MS + spread(random, MAX_MS - MIN_MS)
}

fn backoff(failures: u32, random: f64) -> u64 {
    (interval(random) << failures.clamp(1, 10)).min(BACKOFF_CAP_MS)
}

/// One candidate per group: the primary worktree, then the least in order.
fn representatives(candidates: &[FetchCandidate]) -> BTreeMap<&str, &FetchCandidate> {
    let rank = |c: &FetchCandidate| (!c.primary, c.project_id.clone(), c.repo.clone());
    let mut groups: BTreeMap<&str, &FetchCandidate> = BTreeMap::new();
    for candidate in candidates {
        let current = groups.entry(&candidate.group).or_insert(candidate);
        if rank(candidate) < rank(current) {
            *current = candidate;
        }
    }
    groups
}

/// The groups in the order they appeared.
#[derive(Default)]
struct Schedule {
    states: Vec<(String, GroupState)>,
    not_before: u64,
}

#[derive(Debug, PartialEq, Eq)]
enum Next {
    Fetch(String),
    WakeAt(u64),
    Nothing,
}

impl Schedule {
    /// New groups start spread over one minimum interval, so that opening many
    /// projects never fetches in a burst; vanished ones are dropped.
    fn reconcile(&mut self, groups: &[&str], now: u64, random: &mut dyn FnMut() -> f64) {
        self.states
            .retain(|(group, _)| groups.contains(&group.as_str()));
        for group in groups {
            if !self.states.iter().any(|(known, _)| known == group) {
                let state = GroupState {
                    next_at: now + spread(random(), MIN_MS),
                    failures: 0,
                };
                self.states.push(((*group).to_owned(), state));
            }
        }
    }

    fn next(&self, now: u64) -> Next {
        let at = |state: &GroupState| state.next_at.max(self.not_before);
        let due = self
            .states
            .iter()
            .filter(|(_, state)| at(state) <= now)
            .min_by_key(|(_, state)| state.next_at);
        if let Some((group, _)) = due {
            return Next::Fetch(group.clone());
        }
        match self.states.iter().map(|(_, state)| at(state)).min() {
            Some(wake) => Next::WakeAt(wake),
            None => Next::Nothing,
        }
    }

    fn set(&mut self, group: &str, state: GroupState) {
        if let Some((_, old)) = self.states.iter_mut().find(|(known, _)| known == group) {
            *old = state;
        }
    }

    fn state(&self, group: &str) -> GroupState {
        self.states
            .iter()
            .find(|(known, _)| known == group)
            .map(|(_, state)| *state)
            .unwrap_or_default()
    }
}

#[async_trait]
pub trait FetchBackend: Send + Sync + 'static {
    async fn background_fetch(
        &self,
        cancel: CancellationToken,
        project_id: &str,
        repo: &str,
    ) -> Result<BackgroundFetch, Error>;
}

#[async_trait]
impl FetchBackend for GitService {
    async fn background_fetch(
        &self,
        cancel: CancellationToken,
        project_id: &str,
        repo: &str,
    ) -> Result<BackgroundFetch, Error> {
        GitService::background_fetch(self, &GitCtx::new(cancel), project_id, repo).await
    }
}

/// What the schedule asks and tells.
pub struct FetchHooks {
    pub candidates: Box<dyn Fn() -> Vec<FetchCandidate> + Send>,
    /// Remote refs moved: every worktree of the group.
    pub moved: Box<dyn Fn(Vec<FetchCandidate>) + Send>,
    /// In `[0, 1)`.
    pub random: Box<dyn FnMut() -> f64 + Send>,
}

/// A source of jitter that needs no seed.
pub fn jitter() -> Box<dyn FnMut() -> f64 + Send> {
    Box::new(|| {
        let bits = uuid::Uuid::new_v4().as_u128() as u64 >> 11;
        bits as f64 / (1u64 << 53) as f64
    })
}

pub struct GitBackgroundFetch {
    cancel: CancellationToken,
    task: tokio::sync::Mutex<Option<JoinHandle<()>>>,
}

impl GitBackgroundFetch {
    pub fn start(backend: Arc<dyn FetchBackend>, hooks: FetchHooks) -> Self {
        let cancel = CancellationToken::new();
        let task = tokio::spawn(run(backend, hooks, cancel.clone()));
        Self {
            cancel,
            task: tokio::sync::Mutex::new(Some(task)),
        }
    }

    pub async fn close(&self) {
        self.cancel.cancel();
        if let Some(task) = self.task.lock().await.take() {
            let _ = task.await;
        }
    }
}

async fn run(backend: Arc<dyn FetchBackend>, mut hooks: FetchHooks, cancel: CancellationToken) {
    let started = Instant::now();
    let now = || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let mut schedule = Schedule::default();
    while !cancel.is_cancelled() {
        let candidates = (hooks.candidates)();
        let groups = representatives(&candidates);
        let names: Vec<&str> = groups.keys().copied().collect();
        schedule.reconcile(&names, now(), &mut hooks.random);
        let group = match schedule.next(now()) {
            Next::Fetch(group) => group,
            next => {
                let wait = match next {
                    Next::WakeAt(at) => at.saturating_sub(now()).min(REPLAN_MS),
                    _ => REPLAN_MS,
                };
                tokio::select! {
                    () = sleep(Duration::from_millis(wait)) => continue,
                    () = cancel.cancelled() => break,
                }
            }
        };
        let Some(chosen) = groups.get(group.as_str()) else {
            continue;
        };
        let previous = schedule.state(&group);
        let result = backend
            .background_fetch(cancel.child_token(), &chosen.project_id, &chosen.repo)
            .await;
        if cancel.is_cancelled() {
            break;
        }
        let state = match result {
            Ok(BackgroundFetch::Busy) => GroupState {
                next_at: now() + BUSY_RETRY_MS,
                failures: previous.failures,
            },
            Ok(BackgroundFetch::Done { moved }) => {
                if moved {
                    let members = candidates
                        .iter()
                        .filter(|c| c.group == group)
                        .cloned()
                        .collect();
                    (hooks.moved)(members);
                }
                GroupState {
                    next_at: now() + interval((hooks.random)()),
                    failures: 0,
                }
            }
            Err(_) => {
                let failures = previous.failures + 1;
                GroupState {
                    next_at: now() + backoff(failures, (hooks.random)()),
                    failures,
                }
            }
        };
        schedule.set(&group, state);
        schedule.not_before = now() + GAP_MS;
    }
}

#[cfg(test)]
#[path = "tests/background_fetch.rs"]
mod tests;
