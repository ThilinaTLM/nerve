//! Local speech-to-text: NVIDIA Parakeet TDT on ONNX Runtime (loaded dynamically from a pack).
mod chunk;
mod decode;
mod engine;
pub(crate) mod napi;
mod vocab;

use engine::{Engine, LoadOptions};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) const CANCELLED: &str = "cancelled";

/// One loaded engine. A transcription holds the lock, so a second concurrent call is rejected.
pub struct Shared {
    engine: Mutex<Option<Engine>>,
    closed: AtomicBool,
}

impl Shared {
    pub(crate) fn load(options: &LoadOptions, cancelled: &AtomicBool) -> Result<Self, String> {
        let engine = Engine::load(options, cancelled)?;
        // Cancelled while loading: drop the sessions here instead of handing them to JS.
        if cancelled.load(Ordering::Acquire) {
            return Err(CANCELLED.into());
        }
        Ok(Self {
            engine: Mutex::new(Some(engine)),
            closed: AtomicBool::new(false),
        })
    }

    pub(crate) fn transcribe(
        &self,
        samples: &[i16],
        cancelled: &AtomicBool,
    ) -> Result<String, String> {
        let closed = || Err("The transcription engine is closed".to_string());
        if self.closed.load(Ordering::Acquire) {
            return closed();
        }
        let mut guard = match self.engine.try_lock() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::WouldBlock) => {
                return Err("The transcription engine is busy with another clip".into());
            }
            Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        };
        // `close` may have won the lock between the check above and here.
        if self.closed.load(Ordering::Acquire) {
            return closed();
        }
        let Some(engine) = guard.as_mut() else {
            return closed();
        };
        engine.transcribe(samples, &|| {
            cancelled.load(Ordering::Acquire) || self.closed.load(Ordering::Acquire)
        })
    }

    /// Stops a running transcription at the next step, then frees the sessions.
    pub(crate) fn close(&self) {
        self.closed.store(true, Ordering::Release);
        let mut guard = self.engine.lock().unwrap_or_else(|e| e.into_inner());
        guard.take();
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/mod_e2e.rs"]
mod e2e;
