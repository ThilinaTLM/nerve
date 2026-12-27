//! Stale-while-revalidate for remote lists: no read waits for the remote, not
//! even the first.

use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use futures::future::{BoxFuture, FutureExt};
use nerve_contracts::GithubCacheStatus;
use nerve_git::cli::{FailureCategory, GitError};
use tokio::task::JoinHandle;
use tokio::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

use super::api::is_missing_executable;
use crate::git::Error;
use crate::launches::logs::now_iso;

const TTL: Duration = Duration::from_secs(60);
const LIMIT: usize = 64;

/// Codes that may reach a client; messages and command output never do.
const FAILURE_CODES: [&str; 10] = [
    "GH_CLI_UNAVAILABLE",
    "GH_AUTH_REQUIRED",
    "GH_NO_REMOTE",
    "GH_NO_GITHUB_REMOTE",
    "GH_RATE_LIMITED",
    "GH_API_UNAVAILABLE",
    "GH_FORBIDDEN",
    "GH_NOT_FOUND",
    "GH_API_FAILED",
    "GH_GRAPHQL_FAILED",
];

/// The code of a failed `gh` or API read, recognized from its diagnostics.
fn failure_code(error: &Error) -> Option<String> {
    let Error::Git(error) = error else {
        return None;
    };
    let command = match error {
        GitError::Workflow(error) => {
            return FAILURE_CODES
                .contains(&error.code.as_str())
                .then(|| error.code.clone());
        }
        GitError::Command(command) if command.command.starts_with("gh ") => command,
        _ => return None,
    };
    let text = command.stderr.to_lowercase();
    let has = |signs: &[&str]| signs.iter().any(|sign| text.contains(sign));
    let code = if command.code.is_none() && is_missing_executable(&text) {
        "GH_CLI_UNAVAILABLE"
    } else if has(&[
        "gh auth login",
        "not logged into",
        "not authenticated",
        "http 401",
    ]) {
        "GH_AUTH_REQUIRED"
    } else if has(&["rate limit exceeded", "http 429"])
        || text
            .split_once("rate limit")
            .is_some_and(|(_, rest)| rest.contains("exceeded"))
    {
        "GH_RATE_LIMITED"
    } else if has(&["no git remotes"]) {
        "GH_NO_REMOTE"
    } else if has(&["no github remotes"])
        || text
            .split_once("none of the git remotes")
            .is_some_and(|(_, rest)| rest.contains("github"))
    {
        "GH_NO_GITHUB_REMOTE"
    } else if has(&["http 403"]) {
        "GH_FORBIDDEN"
    } else if has(&["http 404", "could not resolve to a repository"]) {
        "GH_NOT_FOUND"
    } else if command.category == Some(FailureCategory::Timeout)
        || has(&[
            "error connecting to",
            "could not resolve host",
            "dial tcp",
            "network is unreachable",
            "connection refused",
            "connection reset",
            "tls handshake timeout",
        ])
        || (0..10).any(|digit| has(&[&format!("http 50{digit}")]))
    {
        "GH_API_UNAVAILABLE"
    } else {
        return None;
    };
    Some(code.to_string())
}

#[derive(Clone, Debug)]
pub struct Snapshot<T> {
    pub status: GithubCacheStatus,
    pub value: Option<T>,
    pub refreshing: bool,
    pub updated_at: Option<String>,
    pub failure_code: Option<String>,
}

struct Entry<T> {
    key: (String, String),
    /// Tells an entry from a later one of the same key.
    id: u64,
    value: Option<(T, String)>,
    retry_at: Option<Instant>,
    failed: bool,
    failure_code: Option<String>,
    pending: Option<CancellationToken>,
}

struct State<T> {
    /// Oldest first.
    entries: Vec<Entry<T>>,
    ids: u64,
    closed: bool,
}

type Settled = Arc<dyn Fn(&(String, String)) + Send + Sync>;

pub struct RemoteCache<T> {
    state: Arc<Mutex<State<T>>>,
    work: Mutex<Vec<JoinHandle<()>>>,
    settled: Settled,
}

fn lock<T>(state: &Mutex<State<T>>) -> MutexGuard<'_, State<T>> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T: Clone + Send + 'static> RemoteCache<T> {
    /// `settled` hears the key of every finished load.
    pub fn new(settled: impl Fn(&(String, String)) + Send + Sync + 'static) -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                entries: Vec::new(),
                ids: 0,
                closed: false,
            })),
            work: Mutex::default(),
            settled: Arc::new(settled),
        }
    }

    /// What is known of `key`, starting a load when it is due or `refresh`.
    pub fn read<F>(
        &self,
        key: (String, String),
        load: impl FnOnce(CancellationToken) -> F,
        refresh: bool,
    ) -> Result<Snapshot<T>, Error>
    where
        F: Future<Output = Result<T, Error>> + Send + 'static,
    {
        let mut state = lock(&self.state);
        if state.closed {
            return Err(crate::ServiceError::internal("Git remote cache is closed").into());
        }
        let at = match state.entries.iter().position(|entry| entry.key == key) {
            Some(at) => at,
            None => {
                if state.entries.len() >= LIMIT {
                    let oldest = state.entries.remove(0);
                    if let Some(pending) = oldest.pending {
                        pending.cancel();
                    }
                }
                state.ids += 1;
                let id = state.ids;
                state.entries.push(Entry {
                    key: key.clone(),
                    id,
                    value: None,
                    retry_at: None,
                    failed: false,
                    failure_code: None,
                    pending: None,
                });
                state.entries.len() - 1
            }
        };
        let entry = &mut state.entries[at];
        let due = entry.retry_at.is_none_or(|at| Instant::now() >= at);
        if entry.pending.is_none() && (refresh || due) {
            let cancel = CancellationToken::new();
            entry.pending = Some(cancel.clone());
            self.run(key, entry.id, cancel.clone(), load(cancel).boxed());
        }
        let status = match (&entry.pending, &entry.value) {
            (Some(_), None) => GithubCacheStatus::Loading,
            (Some(_), Some(_)) => GithubCacheStatus::Stale,
            (None, None) => GithubCacheStatus::Unavailable,
            (None, Some(_)) if entry.failed => GithubCacheStatus::Stale,
            (None, Some(_)) => GithubCacheStatus::Fresh,
        };
        Ok(Snapshot {
            status,
            value: entry.value.as_ref().map(|(value, _)| value.clone()),
            refreshing: entry.pending.is_some(),
            updated_at: entry.value.as_ref().map(|(_, at)| at.clone()),
            failure_code: entry.failure_code.clone(),
        })
    }

    fn run(
        &self,
        key: (String, String),
        id: u64,
        cancel: CancellationToken,
        load: BoxFuture<'static, Result<T, Error>>,
    ) {
        let (state, settled) = (self.state.clone(), self.settled.clone());
        let task = tokio::spawn(async move {
            let result = load.await;
            let announce = {
                let mut state = lock(&state);
                let closed = state.closed;
                let entry = state.entries.iter_mut().find(|entry| entry.id == id);
                let Some(entry) = entry else {
                    return;
                };
                match result {
                    Ok(value) => {
                        if !cancel.is_cancelled() {
                            entry.value = Some((value, now_iso()));
                            entry.failed = false;
                            entry.failure_code = None;
                        }
                    }
                    // The previous value and its time stay.
                    Err(error) => {
                        entry.failed = true;
                        entry.failure_code = failure_code(&error);
                    }
                }
                entry.retry_at = Some(Instant::now() + TTL);
                entry.pending = None;
                !closed
            };
            if announce {
                settled(&key);
            }
        });
        let mut work = self.work.lock().unwrap_or_else(PoisonError::into_inner);
        work.retain(|task| !task.is_finished());
        work.push(task);
    }

    pub async fn close(&self) {
        {
            let mut state = lock(&self.state);
            state.closed = true;
            for entry in state.entries.drain(..) {
                if let Some(pending) = entry.pending {
                    pending.cancel();
                }
            }
        }
        let work = std::mem::take(&mut *self.work.lock().unwrap_or_else(PoisonError::into_inner));
        for task in work {
            let _ = task.await;
        }
    }
}

#[cfg(test)]
#[path = "tests/cache.rs"]
mod tests;
