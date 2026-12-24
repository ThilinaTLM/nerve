//! Sliding-window failure counter with exponential backoff. Memory only: a
//! restart resets it.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const BASE_BLOCK: Duration = Duration::from_secs(30);
const MAX_BLOCK: Duration = Duration::from_secs(60 * 60);
/// Old keys are dropped once this many are held.
const SWEEP_AT: usize = 1024;

#[derive(Default)]
struct Bucket {
    failures: Vec<Instant>,
    strikes: u32,
    blocked_until: Option<Instant>,
}

impl Bucket {
    fn add(&mut self, limit: usize, window: Duration, now: Instant) {
        self.failures
            .retain(|at| now.saturating_duration_since(*at) < window);
        self.failures.push(now);
        if self.failures.len() >= limit {
            let factor = 1u32.checked_shl(self.strikes).unwrap_or(u32::MAX);
            let block = BASE_BLOCK.saturating_mul(factor).min(MAX_BLOCK);
            self.strikes += 1;
            self.blocked_until = Some(now + block);
            self.failures.clear();
        }
    }
}

#[derive(Default)]
struct State {
    keys: HashMap<String, Bucket>,
    global: Bucket,
}

pub struct FailureLimiter {
    per_key: usize,
    global: usize,
    window: Duration,
    state: Mutex<State>,
}

impl FailureLimiter {
    pub fn new(per_key: usize, global: usize, window: Duration) -> Self {
        FailureLimiter {
            per_key,
            global,
            window,
            state: Mutex::default(),
        }
    }

    /// The seconds to wait when `key` or everyone is blocked.
    pub fn check(&self, key: &str, now: Instant) -> Option<u64> {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let own = state.keys.get(key).and_then(|bucket| bucket.blocked_until);
        let until = own.max(state.global.blocked_until)?;
        let left = until.checked_duration_since(now)?;
        (!left.is_zero()).then(|| left.as_millis().div_ceil(1000) as u64)
    }

    pub fn record_failure(&self, key: &str, now: Instant) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let (per_key, global, window) = (self.per_key, self.global, self.window);
        state
            .keys
            .entry(key.to_owned())
            .or_default()
            .add(per_key, window, now);
        state.global.add(global, window, now);
        if state.keys.len() >= SWEEP_AT {
            let horizon = window + MAX_BLOCK;
            state.keys.retain(|_, bucket| {
                let last = bucket.failures.last().copied().max(bucket.blocked_until);
                last.is_some_and(|last| now.saturating_duration_since(last) <= horizon)
            });
        }
    }

    pub fn record_success(&self, key: &str) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.keys.remove(key);
    }
}

#[cfg(test)]
#[path = "tests/limiter.rs"]
mod tests;
