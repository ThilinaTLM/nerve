//! A FIFO lane per key. Only lane heads compete for the network permits.

use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};

use tokio::sync::oneshot;

use crate::cli::GitError;

pub(super) type Grant = oneshot::Sender<Result<LaneGuard, GitError>>;

struct Waiter {
    key: String,
    network: bool,
    grant: Grant,
}

#[derive(Default)]
struct State {
    waiting: VecDeque<Waiter>,
    active: HashSet<String>,
    active_network: HashSet<String>,
    network: usize,
}

pub(super) struct Queue {
    network_limit: usize,
    queue_limit: usize,
    state: Mutex<State>,
}

/// Holds one lane; dropping it lets the next waiter in.
pub(super) struct LaneGuard {
    queue: Arc<Queue>,
    key: String,
    network: bool,
}

impl LaneGuard {
    pub(super) fn key(&self) -> &str {
        &self.key
    }
}

impl Drop for LaneGuard {
    fn drop(&mut self) {
        {
            let mut state = self.queue.lock();
            state.active.remove(&self.key);
            if self.network {
                state.network -= 1;
                state.active_network.remove(&self.key);
            }
        }
        self.queue.drain();
    }
}

impl Queue {
    pub(super) fn new(network_limit: usize, queue_limit: usize) -> Self {
        Self {
            network_limit,
            queue_limit,
            state: Mutex::new(State::default()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(super) fn push(self: &Arc<Self>, key: String, network: bool, grant: Grant) {
        {
            let mut state = self.lock();
            if state.waiting.len() >= self.queue_limit {
                drop(state);
                let _ = grant.send(Err(GitError::QueueFull));
                return;
            }
            state.waiting.push_back(Waiter {
                key,
                network,
                grant,
            });
        }
        self.drain();
    }

    pub(super) fn has_network_work(&self, key: &str) -> bool {
        let state = self.lock();
        state.active_network.contains(key)
            || state
                .waiting
                .iter()
                .any(|waiter| waiter.key == key && waiter.network)
    }

    /// Drops abandoned waiters and starts every lane head that may run.
    pub(super) fn drain(self: &Arc<Self>) {
        let granted = {
            let mut state = self.lock();
            let mut granted = Vec::new();
            let mut blocked = HashSet::new();
            let mut index = 0;
            while let Some(waiter) = state.waiting.get(index) {
                if waiter.grant.is_closed() {
                    state.waiting.remove(index);
                    continue;
                }
                if blocked.contains(&waiter.key)
                    || state.active.contains(&waiter.key)
                    || (waiter.network && state.network >= self.network_limit)
                {
                    blocked.insert(waiter.key.clone());
                    index += 1;
                    continue;
                }
                let Some(waiter) = state.waiting.remove(index) else {
                    break;
                };
                state.active.insert(waiter.key.clone());
                if waiter.network {
                    state.network += 1;
                    state.active_network.insert(waiter.key.clone());
                }
                granted.push(waiter);
            }
            granted
        };
        // Sent outside the lock: an abandoned grant releases its lane at once.
        for waiter in granted {
            let guard = LaneGuard {
                queue: Arc::clone(self),
                key: waiter.key,
                network: waiter.network,
            };
            let _ = waiter.grant.send(Ok(guard));
        }
    }
}
