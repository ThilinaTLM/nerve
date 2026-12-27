//! Project-wide reads by generation. A hard invalidation rejects the consumers of
//! a generation; an uncertain poll only expires its data, and a read that turned
//! stale while running gets one follow-up.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use futures::FutureExt;
use futures::future::{BoxFuture, Shared};
use nerve_git::cli::GitError;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use super::Error;

const LIMIT: usize = 32;
const TTL: Duration = Duration::from_secs(30);

/// Set when the data of a read may be outdated.
pub type Stale = Arc<AtomicBool>;

pub type Loader<T> =
    Arc<dyn Fn(CancellationToken, Stale) -> BoxFuture<'static, Result<T, Error>> + Send + Sync>;

type Value<T> = Shared<BoxFuture<'static, Result<Arc<T>, Error>>>;

struct Entry<T> {
    project: String,
    root: String,
    id: u64,
    /// `None` while the read runs.
    expires: Option<Instant>,
    cancel: CancellationToken,
    stale: Stale,
    value: Value<T>,
}

struct State<T> {
    entries: VecDeque<Entry<T>>,
    closed: bool,
}

struct Inner<T> {
    state: Mutex<State<T>>,
    next: AtomicU64,
    loads: TaskTracker,
}

pub struct ProjectCache<T>(Arc<Inner<T>>);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn superseded() -> Error {
    GitError::Cancelled.into()
}

fn joined<T>(result: Result<Result<T, Error>, tokio::task::JoinError>) -> Result<T, Error> {
    result.unwrap_or_else(|error| Err(GitError::Other(error.to_string()).into()))
}

impl<T: Send + Sync + 'static> Default for ProjectCache<T> {
    fn default() -> Self {
        Self(Arc::new(Inner {
            state: Mutex::new(State {
                entries: VecDeque::new(),
                closed: false,
            }),
            next: AtomicU64::new(0),
            loads: TaskTracker::new(),
        }))
    }
}

impl<T: Send + Sync + 'static> ProjectCache<T> {
    pub async fn get(
        &self,
        project: &str,
        root: &str,
        load: Loader<T>,
        supersede: bool,
    ) -> Result<Arc<T>, Error> {
        let value = {
            let mut state = lock(&self.0.state);
            if state.closed {
                return Err(GitError::Other("Git project reads are closed".to_string()).into());
            }
            let mut generation = None;
            let mut reused = None;
            if let Some(entry) = state
                .entries
                .iter()
                .find(|entry| entry.project == project && entry.root == root && !supersede)
            {
                if entry.expires.is_none_or(|expires| expires > Instant::now()) {
                    reused = Some(entry.value.clone());
                } else if entry.stale.load(Ordering::Acquire) {
                    // Keeps the generation, so that a real change still rejects
                    // consumers that are summarizing the old data.
                    generation = Some(entry.cancel.clone());
                }
            }
            match reused {
                Some(value) => value,
                None => {
                    let cancel = generation.unwrap_or_else(|| {
                        remove(&mut state, project);
                        if state.entries.len() >= LIMIT
                            && let Some(oldest) = state.entries.pop_front()
                        {
                            oldest.cancel.cancel();
                        }
                        CancellationToken::new()
                    });
                    start(&self.0, &mut state, (project, root), load, cancel, true)
                }
            }
        };
        value.await
    }

    pub fn invalidate(&self, project: &str, uncertain: bool) {
        let mut state = lock(&self.0.state);
        if !uncertain {
            remove(&mut state, project);
            return;
        }
        for entry in state.entries.iter_mut().filter(|e| e.project == project) {
            entry.stale.store(true, Ordering::Release);
            // A running read expires when it ends, because it is stale.
            if entry.expires.is_some() {
                entry.expires = Some(Instant::now());
            }
        }
    }

    pub async fn close(&self) {
        {
            let mut state = lock(&self.0.state);
            state.closed = true;
            for entry in state.entries.drain(..) {
                entry.cancel.cancel();
            }
        }
        self.0.loads.close();
        self.0.loads.wait().await;
    }
}

fn remove<T>(state: &mut State<T>, project: &str) {
    state.entries.retain(|entry| {
        let keep = entry.project != project;
        if !keep {
            entry.cancel.cancel();
        }
        keep
    });
}

fn start<T: Send + Sync + 'static>(
    inner: &Arc<Inner<T>>,
    state: &mut State<T>,
    (project, root): (&str, &str),
    load: Loader<T>,
    cancel: CancellationToken,
    followup: bool,
) -> Value<T> {
    let id = inner.next.fetch_add(1, Ordering::Relaxed);
    let stale = Stale::default();
    let work = inner.loads.spawn(load(cancel.clone(), Arc::clone(&stale)));
    let owner = Arc::clone(inner);
    let (name, path) = (project.to_string(), root.to_string());
    let (token, seen) = (cancel.clone(), Arc::clone(&stale));
    // Spawned, so the entry settles also when every consumer gave up.
    let settled = inner.loads.spawn(async move {
        let result = tokio::select! {
            biased;
            () = token.cancelled() => Err(superseded()),
            done = work => joined(done),
        };
        let mut state = lock(&owner.state);
        let current = state.entries.iter_mut().find(|entry| entry.id == id);
        match (result, current) {
            (Ok(value), Some(entry)) if !token.is_cancelled() => {
                let outdated = seen.load(Ordering::Acquire);
                let now = Instant::now();
                entry.expires = Some(if outdated { now } else { now + TTL });
                if outdated && followup && !state.closed {
                    // Cannot schedule another one: idle polls alone never retry.
                    drop(start(
                        &owner,
                        &mut state,
                        (&name, &path),
                        load,
                        token,
                        false,
                    ));
                }
                Ok(Arc::new(value))
            }
            (result, current) => {
                if let Some(entry) = current {
                    entry.stale.store(true, Ordering::Release);
                    entry.expires = Some(Instant::now());
                }
                Err(result.err().unwrap_or_else(superseded))
            }
        }
    });
    let value = settled.map(joined).boxed().shared();
    state.entries.retain(|entry| entry.project != project);
    state.entries.push_back(Entry {
        project: project.to_string(),
        root: root.to_string(),
        id,
        expires: None,
        cancel,
        stale,
        value: value.clone(),
    });
    value
}

#[cfg(test)]
#[path = "tests/project_cache.rs"]
mod tests;
