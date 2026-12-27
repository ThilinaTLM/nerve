//! The local engines of `nerve-media` behind the model traits.

use async_trait::async_trait;
use nerve_media::speech::{SpeechEngine, SpeechLoad};
use nerve_media::transcription::{TranscriptionEngine, TranscriptionLoad};
use tokio_util::sync::CancellationToken;

use super::speech::{SpeechFiles, SpeechModel, SpeechModels};
use super::transcription::{LocalFiles, LocalModel, LocalModels};

/// ONNX Runtime is loaded from the runtime pack, so every platform with a pack works.
pub struct NativeModels;

#[async_trait]
impl LocalModels for NativeModels {
    fn available(&self) -> bool {
        true
    }

    async fn load(
        &self,
        files: LocalFiles,
        cancel: CancellationToken,
    ) -> Result<Box<dyn LocalModel>, String> {
        let load = TranscriptionLoad {
            runtime_library: files.runtime_library,
            encoder: files.encoder,
            decoder_joint: files.decoder_joint,
            preprocessor: files.preprocessor,
            vocab: files.vocab,
            threads: None,
        };
        Ok(Box::new(TranscriptionEngine::load(load, &cancel).await?))
    }
}

#[async_trait]
impl LocalModel for TranscriptionEngine {
    async fn transcribe(
        &self,
        samples: Vec<i16>,
        cancel: CancellationToken,
    ) -> Result<String, String> {
        TranscriptionEngine::transcribe(self, samples, &cancel).await
    }

    async fn close(&self) {
        TranscriptionEngine::close(self).await;
    }
}

#[async_trait]
impl SpeechModels for NativeModels {
    fn available(&self) -> bool {
        true
    }

    async fn load(
        &self,
        files: SpeechFiles,
        cancel: CancellationToken,
    ) -> Result<Box<dyn SpeechModel>, String> {
        let load = SpeechLoad {
            runtime_library: files.runtime_library,
            model: files.model,
            voices_dir: files.voices_dir,
            threads: None,
        };
        Ok(Box::new(SpeechEngine::load(load, &cancel).await?))
    }
}

#[async_trait]
impl SpeechModel for SpeechEngine {
    async fn synthesize(
        &self,
        text: String,
        voice: String,
        speed: f32,
        cancel: CancellationToken,
    ) -> Result<(u32, Vec<i16>), String> {
        let synthesis = SpeechEngine::synthesize(self, text, voice, speed, &cancel).await?;
        Ok((synthesis.sample_rate, synthesis.samples))
    }

    async fn close(&self) {
        SpeechEngine::close(self).await;
    }
}
