//! The async view of the transcription engine. One clip runs at a time; a second
//! concurrent call is rejected as busy, so the caller orders its requests.

use std::path::PathBuf;
use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use super::engine::LoadOptions;
use super::{CANCELLED, Shared};
use crate::{blocking, onnx};

const PANICKED: &str = "The transcription engine failed unexpectedly";

#[derive(Clone, Debug)]
pub struct TranscriptionLoad {
    /// Fixed for the life of the process.
    pub runtime_library: PathBuf,
    pub encoder: PathBuf,
    pub decoder_joint: PathBuf,
    pub preprocessor: PathBuf,
    pub vocab: PathBuf,
    /// ONNX Runtime intra-op threads; default `min(4, ceil(cores / 2))`.
    pub threads: Option<usize>,
}

#[derive(Clone)]
pub struct TranscriptionEngine {
    shared: Arc<Shared>,
}

fn message(error: String) -> String {
    if error == CANCELLED {
        "Transcription was cancelled".to_string()
    } else {
        error
    }
}

impl TranscriptionEngine {
    pub async fn load(
        options: TranscriptionLoad,
        token: &CancellationToken,
    ) -> Result<Self, String> {
        let options = LoadOptions {
            runtime_library: options.runtime_library,
            encoder: options.encoder,
            decoder_joint: options.decoder_joint,
            preprocessor: options.preprocessor,
            vocab: options.vocab,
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

    /// `samples` are 16 kHz mono PCM16, at most 8 minutes.
    pub async fn transcribe(
        &self,
        samples: Vec<i16>,
        token: &CancellationToken,
    ) -> Result<String, String> {
        let shared = Arc::clone(&self.shared);
        blocking::run(token, PANICKED, move |cancelled| {
            shared.transcribe(&samples, cancelled)
        })
        .await
        .map_err(message)
    }

    /// Stops a running transcription at the next step and frees the sessions.
    pub async fn close(&self) {
        let shared = Arc::clone(&self.shared);
        let _ = tokio::task::spawn_blocking(move || shared.close()).await;
    }
}
