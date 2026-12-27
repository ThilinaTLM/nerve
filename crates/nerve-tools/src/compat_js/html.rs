use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::{Semaphore, oneshot};
use tokio_util::sync::CancellationToken;

use super::engine::{CompatBundle, Engine, JsError};

/// The limit of both the HTML input and the Markdown output.
pub const HTML_MAX_BYTES: usize = 8 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(10);
const ACTIVE: usize = 2;
const QUEUED: usize = 16;
const MEMORY_LIMIT: usize = 1024 * 1024 * 1024;
const STACK_LIMIT: usize = 8 * 1024 * 1024;
const THREAD_STACK: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct HtmlError {
    pub code: &'static str,
    pub message: String,
    pub retryable: bool,
}

fn error(code: &'static str, message: impl Into<String>, retryable: bool) -> HtmlError {
    HtmlError {
        code,
        message: message.into(),
        retryable,
    }
}

fn aborted() -> HtmlError {
    error(
        "HTML_CONVERSION_ABORTED",
        "HTML conversion was aborted.",
        false,
    )
}

fn worker_failed(reason: impl std::fmt::Display) -> HtmlError {
    let message = format!("HTML conversion worker failed: {reason}");
    error("HTML_CONVERSION_WORKER_FAILED", message, false)
}

/// HTML to Markdown, a fresh runtime for every page. Cloning shares the limits.
#[derive(Clone)]
pub struct HtmlHost {
    bundle: CompatBundle,
    slots: Arc<Semaphore>,
    waiting: Arc<AtomicUsize>,
    timeout: Duration,
}

/// Counts a conversion that waits for a slot, until it is dropped.
struct Waiting<'a>(&'a AtomicUsize);

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Stops the script when the caller no longer waits for it.
struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

impl HtmlHost {
    pub fn new(bundle: CompatBundle) -> Self {
        Self {
            bundle,
            slots: Arc::new(Semaphore::new(ACTIVE)),
            waiting: Arc::default(),
            timeout: TIMEOUT,
        }
    }

    /// A shorter time limit, for tests.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub async fn convert(
        &self,
        source: String,
        cancel: &CancellationToken,
    ) -> Result<String, HtmlError> {
        if cancel.is_cancelled() {
            return Err(aborted());
        }
        if source.len() > HTML_MAX_BYTES {
            let message = "HTML input exceeds the 8 MiB conversion limit.";
            return Err(error("HTML_CONVERSION_INPUT_TOO_LARGE", message, false));
        }
        let slot = match self.slots.clone().try_acquire_owned() {
            Ok(slot) => slot,
            Err(_) => {
                if self.waiting.fetch_add(1, Ordering::AcqRel) >= QUEUED {
                    self.waiting.fetch_sub(1, Ordering::AcqRel);
                    let message = "HTML conversion capacity is full; retry later.";
                    return Err(error("HTML_CONVERSION_QUEUE_FULL", message, true));
                }
                let _waiting = Waiting(&self.waiting);
                tokio::select! {
                    biased;
                    () = cancel.cancelled() => return Err(aborted()),
                    slot = self.slots.clone().acquire_owned() => slot.map_err(worker_failed)?,
                }
            }
        };

        let stop = Arc::new(AtomicBool::new(false));
        let _stop = StopOnDrop(stop.clone());
        let (reply, result) = oneshot::channel();
        let bundle = self.bundle.clone();
        std::thread::Builder::new()
            .name("nerve-compat-html".to_owned())
            .stack_size(THREAD_STACK)
            .spawn(move || {
                // Held until the script has stopped, so at most `ACTIVE` ever run.
                let _slot = slot;
                let outcome = Engine::new(&bundle, MEMORY_LIMIT, STACK_LIMIT, move || {
                    stop.load(Ordering::Acquire)
                })
                .and_then(|engine| engine.call::<_, String>("htmlToMarkdown", (source,)));
                let _ = reply.send(outcome);
            })
            .map_err(|cause| {
                let message = format!("Could not start HTML conversion worker: {cause}");
                error("HTML_CONVERSION_WORKER_FAILED", message, false)
            })?;

        let outcome = tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(aborted()),
            outcome = result => outcome.map_err(worker_failed)?,
            () = tokio::time::sleep(self.timeout) => {
                let limit = self.timeout.as_millis();
                let message = format!("HTML conversion exceeded the {limit} ms time limit.");
                return Err(error("HTML_CONVERSION_TIMEOUT", message, true));
            }
        };
        match outcome {
            Ok(markdown) if markdown.len() > HTML_MAX_BYTES => Err(error(
                "HTML_CONVERSION_OUTPUT_TOO_LARGE",
                "Converted Markdown exceeds the 8 MiB output limit.",
                false,
            )),
            Ok(markdown) => Ok(markdown),
            Err(JsError::Thrown(message)) => Err(error("HTML_CONVERSION_FAILED", message, false)),
            Err(cause) => Err(error("HTML_CONVERSION_FAILED", cause.to_string(), false)),
        }
    }
}
