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
mod tests {
    use super::*;

    #[test]
    fn a_closed_engine_reports_closed_even_while_the_lock_is_held() {
        let shared = std::sync::Arc::new(Shared {
            engine: Mutex::new(None),
            closed: AtomicBool::new(false),
        });
        let guard = shared.engine.lock().unwrap();
        // Lock held (as by a running transcription): busy until closed is set.
        let busy = shared.transcribe(&[0; 8], &AtomicBool::new(false));
        assert!(busy.unwrap_err().contains("busy"));
        shared.closed.store(true, Ordering::Release);
        let closed = shared.transcribe(&[0; 8], &AtomicBool::new(false));
        assert!(closed.unwrap_err().contains("closed"));
        drop(guard);
        assert!(
            shared
                .transcribe(&[0; 8], &AtomicBool::new(false))
                .unwrap_err()
                .contains("closed")
        );
    }
}

#[cfg(test)]
mod e2e {
    use super::engine::LoadOptions;
    use super::*;
    use std::path::PathBuf;
    use std::time::Instant;

    fn rss_peak_mb() -> u64 {
        std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("VmHWM:"))
                    .and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())
            })
            .map_or(0, |kb| kb / 1024)
    }

    fn read_wav(path: &str) -> Vec<i16> {
        let bytes = std::fs::read(path).expect("wav");
        let data = bytes
            .windows(4)
            .position(|w| w == b"data")
            .expect("data chunk")
            + 8;
        bytes[data..]
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect()
    }

    /// Opt-in: NERVE_PARAKEET_E2E_DIR (pack folder with encoder-model.int8.onnx,
    /// decoder_joint-model.int8.onnx, nemo80.onnx|nemo128.onnx, vocab.txt),
    /// NERVE_PARAKEET_E2E_RUNTIME (libonnxruntime), NERVE_PARAKEET_E2E_WAV (16 kHz mono
    /// PCM16 WAV, comma separated) and optionally NERVE_PARAKEET_E2E_EXPECT (lowercase
    /// text that the first clip must contain). Prints load time, RTF and peak RSS.
    #[test]
    fn real_pack_transcribes_a_clip() {
        let (Ok(dir), Ok(runtime), Ok(wavs)) = (
            std::env::var("NERVE_PARAKEET_E2E_DIR"),
            std::env::var("NERVE_PARAKEET_E2E_RUNTIME"),
            std::env::var("NERVE_PARAKEET_E2E_WAV"),
        ) else {
            return;
        };
        let dir = PathBuf::from(dir);
        let preprocessor = ["nemo128.onnx", "nemo80.onnx"]
            .iter()
            .map(|n| dir.join(n))
            .find(|p| p.is_file())
            .expect("preprocessor");
        let options = LoadOptions {
            runtime_library: PathBuf::from(runtime),
            encoder: dir.join("encoder-model.int8.onnx"),
            decoder_joint: dir.join("decoder_joint-model.int8.onnx"),
            preprocessor,
            vocab: dir.join("vocab.txt"),
            threads: crate::core::onnx::default_threads(),
        };
        let started = Instant::now();
        let shared = Shared::load(&options, &AtomicBool::new(false)).expect("load");
        println!(
            "load {:.2}s, rss peak {} MB",
            started.elapsed().as_secs_f64(),
            rss_peak_mb()
        );
        for (i, wav) in wavs.split(',').enumerate() {
            let samples = read_wav(wav);
            let seconds = samples.len() as f64 / 16_000.0;
            let started = Instant::now();
            let text = shared
                .transcribe(&samples, &AtomicBool::new(false))
                .expect("transcribe");
            let took = started.elapsed().as_secs_f64();
            println!(
                "{wav}: {seconds:.1}s audio, {took:.2}s, RTF {:.3}, rss peak {} MB\n{text}",
                took / seconds,
                rss_peak_mb()
            );
            if i == 0
                && let Ok(expect) = std::env::var("NERVE_PARAKEET_E2E_EXPECT")
            {
                assert!(text.to_lowercase().contains(&expect), "got: {text}");
            }
        }
    }
}
