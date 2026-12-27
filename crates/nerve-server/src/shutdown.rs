//! The steps of a stop: how long each took, and which one is running when the
//! cap ends the process.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

#[derive(Clone, Default)]
pub struct Steps(Arc<Mutex<&'static str>>);

impl Steps {
    pub async fn run<T>(&self, name: &'static str, step: impl Future<Output = T>) -> T {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = name;
        let started = Instant::now();
        let done = step.await;
        let ms = started.elapsed().as_millis() as u64;
        tracing::debug!(step = name, ms, "stopped");
        done
    }

    /// The step that runs, or the last one that did.
    pub fn current(&self) -> &'static str {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
