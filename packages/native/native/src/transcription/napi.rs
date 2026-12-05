use super::engine::LoadOptions;
use super::{CANCELLED, Shared};
use crate::core::cancellation::CancellationToken;
use crate::core::onnx::default_threads;
use napi::bindgen_prelude::{AsyncTask, Int16Array, Result, Task};
use napi::{Env, Error};
use napi_derive::napi;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

fn guarded<T>(work: impl FnOnce() -> std::result::Result<T, String>) -> Result<T> {
    match catch_unwind(AssertUnwindSafe(work)) {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(message)) if message == CANCELLED => {
            Err(Error::from_reason("Transcription was cancelled"))
        }
        Ok(Err(message)) => Err(Error::from_reason(message)),
        Err(_) => Err(Error::from_reason(
            "The transcription engine failed unexpectedly",
        )),
    }
}

#[napi]
#[derive(Default)]
pub struct NativeTranscriptionCancel {
    token: CancellationToken,
}

#[napi]
impl NativeTranscriptionCancel {
    #[napi(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    #[napi]
    pub fn cancel(&self) {
        self.token.cancel();
    }
}

#[napi(object)]
pub struct NativeParakeetLoadOptions {
    pub runtime_library_path: String,
    pub encoder_path: String,
    pub decoder_joint_path: String,
    pub preprocessor_path: String,
    pub vocab_path: String,
    pub threads: Option<u32>,
}

#[napi(object)]
pub struct NativeTranscription {
    pub text: String,
}

#[napi]
pub struct NativeParakeetEngine {
    shared: Arc<Shared>,
}

pub struct TranscriptionLoadTask {
    options: LoadOptions,
    cancelled: Arc<AtomicBool>,
}

impl Task for TranscriptionLoadTask {
    type Output = Shared;
    type JsValue = NativeParakeetEngine;

    fn compute(&mut self) -> Result<Self::Output> {
        guarded(|| Shared::load(&self.options, &self.cancelled))
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(NativeParakeetEngine {
            shared: Arc::new(output),
        })
    }
}

#[napi]
pub fn load_parakeet_engine(
    options: NativeParakeetLoadOptions,
    cancel: &NativeTranscriptionCancel,
) -> AsyncTask<TranscriptionLoadTask> {
    AsyncTask::new(TranscriptionLoadTask {
        options: LoadOptions {
            runtime_library: PathBuf::from(options.runtime_library_path),
            encoder: PathBuf::from(options.encoder_path),
            decoder_joint: PathBuf::from(options.decoder_joint_path),
            preprocessor: PathBuf::from(options.preprocessor_path),
            vocab: PathBuf::from(options.vocab_path),
            threads: options
                .threads
                .map_or_else(default_threads, |t| t.clamp(1, 16) as usize),
        },
        cancelled: cancel.token.owned_flag(),
    })
}

pub struct TranscribeTask {
    shared: Arc<Shared>,
    samples: Int16Array,
    cancelled: Arc<AtomicBool>,
}

impl Task for TranscribeTask {
    type Output = String;
    type JsValue = NativeTranscription;

    fn compute(&mut self) -> Result<Self::Output> {
        guarded(|| {
            self.shared
                .transcribe(self.samples.as_ref(), &self.cancelled)
        })
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(NativeTranscription { text: output })
    }
}

pub struct TranscriptionCloseTask {
    shared: Arc<Shared>,
}

impl Task for TranscriptionCloseTask {
    type Output = ();
    type JsValue = ();

    fn compute(&mut self) -> Result<Self::Output> {
        guarded(|| {
            self.shared.close();
            Ok(())
        })
    }

    fn resolve(&mut self, _env: Env, _output: Self::Output) -> Result<Self::JsValue> {
        Ok(())
    }
}

#[napi]
impl NativeParakeetEngine {
    #[napi]
    pub fn transcribe(
        &self,
        samples: Int16Array,
        cancel: &NativeTranscriptionCancel,
    ) -> AsyncTask<TranscribeTask> {
        AsyncTask::new(TranscribeTask {
            shared: self.shared.clone(),
            samples,
            cancelled: cancel.token.owned_flag(),
        })
    }

    #[napi]
    pub fn close(&self) -> AsyncTask<TranscriptionCloseTask> {
        AsyncTask::new(TranscriptionCloseTask {
            shared: self.shared.clone(),
        })
    }
}
