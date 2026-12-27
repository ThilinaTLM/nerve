//! Local text-to-speech: misaki G2P + Kokoro on ONNX Runtime (loaded dynamically from a pack).
mod api;
pub mod engine;
mod phonemize;
mod tokens;
mod vocab;

use engine::{Engine, LoadOptions};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

pub use api::{SpeechEngine, SpeechLoad};
pub use engine::Synthesis;

pub const CANCELLED: &str = "cancelled";

/// One loaded engine. A synthesis holds the lock, so a second concurrent call is rejected.
pub struct Shared {
    engine: Mutex<Option<Engine>>,
    closed: AtomicBool,
}

impl Shared {
    pub fn load(options: &LoadOptions, cancelled: &AtomicBool) -> Result<Self, String> {
        Ok(Self {
            engine: Mutex::new(Some(Engine::load(options, cancelled)?)),
            closed: AtomicBool::new(false),
        })
    }

    pub fn synthesize(
        &self,
        text: &str,
        voice: &str,
        speed: f32,
        cancelled: &AtomicBool,
    ) -> Result<Synthesis, String> {
        let mut guard = match self.engine.try_lock() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::WouldBlock) => {
                return Err("The speech engine is busy with another synthesis".into());
            }
            Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        };
        let engine = guard.as_mut().ok_or("The speech engine is closed")?;
        engine.synthesize(text, voice, speed, &|| {
            cancelled.load(Ordering::Acquire) || self.closed.load(Ordering::Acquire)
        })
    }

    /// Stops a running synthesis at the next chunk, then frees the session.
    pub fn close(&self) {
        self.closed.store(true, Ordering::Release);
        let mut guard = self.engine.lock().unwrap_or_else(|e| e.into_inner());
        guard.take();
    }
}
