//! Currency of captures and admissions: counters that writers bump and readers compare.
//!
//! Every check is a few atomic loads, so it may run inside a database job.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// A generation counter. Cloning shares the value.
#[derive(Debug, Clone, Default)]
pub struct Counter(Arc<AtomicU64>);

impl Counter {
    pub fn get(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }

    /// Call before the operation that changed something replies.
    pub fn bump(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

type Probe = Arc<dyn Fn() -> bool + Send + Sync>;

#[derive(Clone)]
enum Check {
    Counter(Counter, u64),
    /// A memory-only comparison with a value owned elsewhere.
    Probe(Probe),
}

/// What was seen when something was prepared.
#[derive(Clone, Default)]
pub struct Fence {
    checks: Vec<Check>,
}

impl Fence {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records the counter's value now. Record before reading the data it covers.
    pub fn watch(&mut self, counter: &Counter) {
        self.checks
            .push(Check::Counter(counter.clone(), counter.get()));
    }

    /// `probe` must only read memory and never wait.
    pub fn probe(&mut self, probe: impl Fn() -> bool + Send + Sync + 'static) {
        self.checks.push(Check::Probe(Arc::new(probe)));
    }

    pub fn include(&mut self, other: &Fence) {
        self.checks.extend(other.checks.iter().cloned());
    }

    pub fn is_current(&self) -> bool {
        self.checks.iter().all(|check| match check {
            Check::Counter(counter, seen) => counter.get() == *seen,
            Check::Probe(probe) => probe(),
        })
    }
}

impl std::fmt::Debug for Fence {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Fence({} checks)", self.checks.len())
    }
}
