//! One script in a fresh runtime on its own thread.

use crate::host::{self, HostCalls};
use crate::oneshot::{self, Limits, Message, Script, Status};
use crate::{MAX_ACTIVE_SCRIPTS, strip_types};
use nerve_compat::json::replace_lone_surrogates;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

/// `console` and `host.call`, evaluated before the caller's preludes.
const BASE_PRELUDE: &str = include_str!("../js/base.js");

/// Time the engine thread gets past the script timeout to report its exit.
const EXIT_GRACE: Duration = Duration::from_secs(5);

static SLOTS: LazyLock<Arc<Semaphore>> =
    LazyLock::new(|| Arc::new(Semaphore::new(MAX_ACTIVE_SCRIPTS)));

#[derive(Clone, Debug)]
pub struct ScriptLimits {
    pub memory_bytes: usize,
    pub timeout: Duration,
    pub max_host_calls: u32,
    /// Host methods that never count toward `max_host_calls`; the timeout bounds them.
    pub uncounted_host_methods: Vec<String>,
    pub max_output_bytes: usize,
}

impl Default for ScriptLimits {
    fn default() -> Self {
        Self {
            memory_bytes: 256 * 1024 * 1024,
            timeout: Duration::from_secs(120),
            max_host_calls: 200,
            uncounted_host_methods: Vec::new(),
            max_output_bytes: 256 * 1024,
        }
    }
}

/// A trusted classic script evaluated before the module.
pub struct Prelude {
    pub name: String,
    pub source: String,
}

pub struct ScriptRequest {
    /// An ES module; top-level await is allowed.
    pub code: String,
    /// Strip TypeScript types first.
    pub typescript: bool,
    pub preludes: Vec<Prelude>,
    pub limits: ScriptLimits,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptStatus {
    Completed,
    Failed,
    TimedOut,
    Cancelled,
    MemoryLimit,
}

impl ScriptStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::TimedOut => "timed_out",
            Self::Cancelled => "cancelled",
            Self::MemoryLimit => "memory_limit",
        }
    }
}

/// A host call that was answered before the script ended.
#[derive(Clone, Debug)]
pub struct HostCallRecord {
    pub method: String,
    pub ok: bool,
    pub duration: Duration,
}

#[derive(Debug)]
pub struct ScriptOutcome {
    pub status: ScriptStatus,
    pub error: Option<String>,
    pub output: String,
    pub output_truncated: bool,
    pub host_calls: Vec<HostCallRecord>,
    pub duration: Duration,
    pub memory_used_bytes: u64,
}

impl ScriptOutcome {
    fn unstarted(status: ScriptStatus, error: Option<String>) -> Self {
        Self {
            status,
            error,
            output: String::new(),
            output_truncated: false,
            host_calls: Vec::new(),
            duration: Duration::ZERO,
            memory_used_bytes: 0,
        }
    }
}

/// A request the engine refuses to start; a script that ran and failed is an outcome.
#[derive(Debug, thiserror::Error)]
pub enum ScriptError {
    #[error("Script exceeds the code size limit")]
    CodeTooLarge,
    #[error("Preludes exceed the size limit")]
    PreludesTooLarge,
    #[error("Invalid timeoutMs")]
    Timeout,
    #[error("Invalid memoryBytes")]
    Memory,
    #[error("Too many active sandbox scripts")]
    Busy,
    #[error("sandbox thread: {0}")]
    Thread(std::io::Error),
}

/// Runs `request`. Dropping the future cancels the script.
pub async fn run_script(
    request: ScriptRequest,
    host: Arc<dyn HostCalls>,
    cancel: CancellationToken,
) -> Result<ScriptOutcome, ScriptError> {
    let ScriptRequest {
        mut code,
        typescript,
        preludes,
        limits,
    } = request;
    if typescript {
        match strip_types(&code) {
            Ok(stripped) => code = stripped,
            Err(error) => {
                return Ok(ScriptOutcome::unstarted(
                    ScriptStatus::Failed,
                    Some(error.message),
                ));
            }
        }
    }
    // The same outcome as a cancellation mid-run, so callers see one path.
    if cancel.is_cancelled() {
        return Ok(ScriptOutcome::unstarted(ScriptStatus::Cancelled, None));
    }
    if code.len() > oneshot::MAX_CODE_BYTES {
        return Err(ScriptError::CodeTooLarge);
    }
    let mut all = vec![("nerve:base".to_string(), BASE_PRELUDE.to_string())];
    all.extend(preludes.into_iter().map(|p| (p.name, p.source)));
    if all[1..].iter().map(|(_, s)| s.len()).sum::<usize>() > oneshot::MAX_PRELUDE_BYTES {
        return Err(ScriptError::PreludesTooLarge);
    }
    if limits.timeout < Duration::from_millis(1) {
        return Err(ScriptError::Timeout);
    }
    if limits.memory_bytes < 1024 * 1024 {
        return Err(ScriptError::Memory);
    }
    let slot = SLOTS
        .clone()
        .try_acquire_owned()
        .map_err(|_| ScriptError::Busy)?;
    let deadline = limits.timeout.saturating_add(EXIT_GRACE);
    let script = Script {
        preludes: all,
        name: if typescript { "script.ts" } else { "script.js" }.into(),
        code,
    };
    let limits = Limits {
        memory_bytes: limits.memory_bytes,
        timeout: limits.timeout,
        max_host_calls: limits.max_host_calls,
        uncounted_host_methods: limits.uncounted_host_methods,
        max_output_bytes: limits.max_output_bytes,
    };

    let (messages, receiver) = channel();
    let cancelled = Arc::new(AtomicBool::new(false));
    let records = Arc::new(Mutex::new(Vec::new()));
    let (exit, mut exited) = tokio::sync::oneshot::channel();
    let thread_cancelled = cancelled.clone();
    let handle = tokio::runtime::Handle::current();
    let replies = messages.clone();
    let answered = records.clone();
    std::thread::Builder::new()
        .name("nerve-sandbox".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            let _slot = slot;
            let call = Box::new(move |id, method: String, args: String| {
                let (host, replies, answered) = (host.clone(), replies.clone(), answered.clone());
                host::begin(&handle, async move {
                    let started = Instant::now();
                    let args = replace_lone_surrogates(&args).into_owned();
                    let result = host.call(0, method.clone(), args).await;
                    answered.lock().unwrap().push(HostCallRecord {
                        method,
                        ok: result.is_ok(),
                        duration: started.elapsed(),
                    });
                    let _ = replies.send(Message::Reply { id, result });
                });
            });
            let outcome = oneshot::contain_panic(|| {
                oneshot::run(script, limits, receiver, thread_cancelled, call)
            });
            let _ = exit.send(outcome);
        })
        .map_err(ScriptError::Thread)?;

    let stop = CancelOnDrop {
        cancelled,
        messages,
    };
    // The engine enforces its timeout itself; the watchdog only fires when the exit
    // never arrives (a crashed or stuck thread), so the caller cannot hang.
    let watchdog = tokio::time::sleep(deadline);
    tokio::pin!(watchdog);
    let mut asked = false;
    let outcome = loop {
        tokio::select! {
            outcome = &mut exited => break outcome.ok(),
            () = cancel.cancelled(), if !asked => {
                asked = true;
                stop.now();
            }
            () = &mut watchdog => break None,
        }
    };
    let host_calls = std::mem::take(&mut *records.lock().unwrap());
    Ok(match outcome {
        Some(outcome) => ScriptOutcome {
            status: match outcome.status {
                Status::Completed => ScriptStatus::Completed,
                Status::Failed => ScriptStatus::Failed,
                Status::TimedOut => ScriptStatus::TimedOut,
                Status::Cancelled => ScriptStatus::Cancelled,
                Status::MemoryLimit => ScriptStatus::MemoryLimit,
            },
            error: outcome.error,
            output: outcome.output,
            output_truncated: outcome.output_truncated,
            host_calls,
            duration: outcome.duration,
            memory_used_bytes: u64::try_from(outcome.memory_used_bytes).unwrap_or(0),
        },
        None => ScriptOutcome {
            host_calls,
            ..ScriptOutcome::unstarted(
                ScriptStatus::Failed,
                Some("The sandbox did not exit after its deadline".into()),
            )
        },
    })
}

struct CancelOnDrop {
    cancelled: Arc<AtomicBool>,
    messages: std::sync::mpsc::Sender<Message>,
}

impl CancelOnDrop {
    fn now(&self) {
        self.cancelled.store(true, Ordering::Release);
        let _ = self.messages.send(Message::Cancel);
    }
}

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.now();
    }
}

#[cfg(test)]
#[path = "tests/script.rs"]
mod tests;
