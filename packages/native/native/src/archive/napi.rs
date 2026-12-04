use super::{CANCELLED, Format, Request, extract_entry};
use crate::core::cancellation::CancellationToken;
use napi::bindgen_prelude::{AsyncTask, Result, Task};
use napi::{Env, Error};
use napi_derive::napi;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

#[napi]
#[derive(Default)]
pub struct NativeArchiveCancel {
    token: CancellationToken,
}

#[napi]
impl NativeArchiveCancel {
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
pub struct NativeExtractEntryOptions {
    pub archive_path: String,
    pub format: String,
    pub entry: String,
    pub destination: String,
    pub max_bytes: f64,
}

#[napi(object)]
pub struct NativeExtractedEntry {
    pub bytes: f64,
}

pub struct ExtractTask {
    archive: PathBuf,
    format: Format,
    entry: String,
    destination: PathBuf,
    max_bytes: u64,
    cancelled: Arc<AtomicBool>,
}

impl Task for ExtractTask {
    type Output = u64;
    type JsValue = NativeExtractedEntry;

    fn compute(&mut self) -> Result<Self::Output> {
        let request = Request {
            archive: &self.archive,
            format: self.format,
            entry: &self.entry,
            destination: &self.destination,
            max_bytes: self.max_bytes,
        };
        match catch_unwind(AssertUnwindSafe(|| {
            extract_entry(&request, &self.cancelled)
        })) {
            Ok(Ok(bytes)) => Ok(bytes),
            Ok(Err(m)) if m == CANCELLED => Err(Error::from_reason("Extraction was cancelled")),
            Ok(Err(m)) => Err(Error::from_reason(m)),
            Err(_) => Err(Error::from_reason("Archive extraction failed unexpectedly")),
        }
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(NativeExtractedEntry {
            bytes: output as f64,
        })
    }
}

#[napi]
pub fn extract_archive_entry(
    options: NativeExtractEntryOptions,
    cancel: &NativeArchiveCancel,
) -> Result<AsyncTask<ExtractTask>> {
    if !(options.max_bytes.is_finite() && options.max_bytes >= 1.0) {
        return Err(Error::from_reason("Invalid maxBytes"));
    }
    Ok(AsyncTask::new(ExtractTask {
        archive: PathBuf::from(options.archive_path),
        format: Format::parse(&options.format).map_err(Error::from_reason)?,
        entry: options.entry,
        destination: PathBuf::from(options.destination),
        max_bytes: options.max_bytes as u64,
        cancelled: cancel.token.owned_flag(),
    }))
}
