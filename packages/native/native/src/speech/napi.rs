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
        Ok(Err(message)) if message == CANCELLED => Err(Error::from_reason("Speech was cancelled")),
        Ok(Err(message)) => Err(Error::from_reason(message)),
        Err(_) => Err(Error::from_reason("The speech engine failed unexpectedly")),
    }
}

#[napi]
#[derive(Default)]
pub struct NativeSpeechCancel {
    token: CancellationToken,
}

#[napi]
impl NativeSpeechCancel {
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
pub struct NativeKokoroLoadOptions {
    pub runtime_library_path: String,
    pub model_path: String,
    pub voices_dir: String,
    pub threads: Option<u32>,
}

#[napi(object)]
pub struct NativeSynthesisResult {
    pub sample_rate: u32,
    pub samples: Int16Array,
}

#[napi]
pub struct NativeKokoroEngine {
    shared: Arc<Shared>,
}

pub struct LoadTask {
    options: LoadOptions,
    cancelled: Arc<AtomicBool>,
}

impl Task for LoadTask {
    type Output = Shared;
    type JsValue = NativeKokoroEngine;

    fn compute(&mut self) -> Result<Self::Output> {
        guarded(|| Shared::load(&self.options, &self.cancelled))
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(NativeKokoroEngine {
            shared: Arc::new(output),
        })
    }
}

#[napi]
pub fn load_kokoro_engine(
    options: NativeKokoroLoadOptions,
    cancel: &NativeSpeechCancel,
) -> AsyncTask<LoadTask> {
    AsyncTask::new(LoadTask {
        options: LoadOptions {
            runtime_library: PathBuf::from(options.runtime_library_path),
            model: PathBuf::from(options.model_path),
            voices_dir: PathBuf::from(options.voices_dir),
            threads: options
                .threads
                .map_or_else(default_threads, |t| t.clamp(1, 16) as usize),
        },
        cancelled: cancel.token.owned_flag(),
    })
}

pub struct SynthesizeTask {
    shared: Arc<Shared>,
    text: String,
    voice: String,
    speed: f32,
    cancelled: Arc<AtomicBool>,
}

impl Task for SynthesizeTask {
    type Output = super::engine::Synthesis;
    type JsValue = NativeSynthesisResult;

    fn compute(&mut self) -> Result<Self::Output> {
        guarded(|| {
            self.shared
                .synthesize(&self.text, &self.voice, self.speed, &self.cancelled)
        })
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(NativeSynthesisResult {
            sample_rate: output.sample_rate,
            samples: Int16Array::new(output.samples),
        })
    }
}

pub struct CloseTask {
    shared: Arc<Shared>,
}

impl Task for CloseTask {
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
impl NativeKokoroEngine {
    #[napi]
    pub fn synthesize(
        &self,
        text: String,
        voice: String,
        speed: f64,
        cancel: &NativeSpeechCancel,
    ) -> AsyncTask<SynthesizeTask> {
        AsyncTask::new(SynthesizeTask {
            shared: self.shared.clone(),
            text,
            voice,
            speed: speed as f32,
            cancelled: cancel.token.owned_flag(),
        })
    }

    #[napi]
    pub fn close(&self) -> AsyncTask<CloseTask> {
        AsyncTask::new(CloseTask {
            shared: self.shared.clone(),
        })
    }
}
