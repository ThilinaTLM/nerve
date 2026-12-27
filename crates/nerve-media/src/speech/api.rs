//! The async view of the speech engine. One synthesis runs at a time; a second
//! concurrent call is rejected as busy, so the caller orders its requests.

use std::path::PathBuf;
use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use super::engine::{LoadOptions, Synthesis};
use super::{CANCELLED, Shared};
use crate::{blocking, onnx};

const PANICKED: &str = "The speech engine failed unexpectedly";

#[derive(Clone, Debug)]
pub struct SpeechLoad {
    /// Fixed for the life of the process.
    pub runtime_library: PathBuf,
    pub model: PathBuf,
    pub voices_dir: PathBuf,
    /// ONNX Runtime intra-op threads; default `min(4, ceil(cores / 2))`.
    pub threads: Option<usize>,
}

#[derive(Clone)]
pub struct SpeechEngine {
    shared: Arc<Shared>,
}

fn message(error: String) -> String {
    if error == CANCELLED {
        "Speech was cancelled".to_string()
    } else {
        error
    }
}

impl SpeechEngine {
    pub async fn load(options: SpeechLoad, token: &CancellationToken) -> Result<Self, String> {
        let options = LoadOptions {
            runtime_library: options.runtime_library,
            model: options.model,
            voices_dir: options.voices_dir,
            threads: options
                .threads
                .map_or_else(onnx::default_threads, |threads| threads.clamp(1, 16)),
        };
        let shared = blocking::run(token, PANICKED, move |cancelled| {
            Shared::load(&options, cancelled)
        })
        .await
        .map_err(message)?;
        Ok(Self {
            shared: Arc::new(shared),
        })
    }

    pub async fn synthesize(
        &self,
        text: String,
        voice: String,
        speed: f32,
        token: &CancellationToken,
    ) -> Result<Synthesis, String> {
        let shared = Arc::clone(&self.shared);
        blocking::run(token, PANICKED, move |cancelled| {
            shared.synthesize(&text, &voice, speed, cancelled)
        })
        .await
        .map_err(message)
    }

    /// Stops a running synthesis at the next chunk and frees the session.
    pub async fn close(&self) {
        let shared = Arc::clone(&self.shared);
        let _ = tokio::task::spawn_blocking(move || shared.close()).await;
    }
}
