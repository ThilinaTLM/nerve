//! The lifecycle `bash` and `python_exec` share: bounded and live output, a graceful and
//! then forced stop at the time limit, a forced stop on Stop, and the result.

mod capture;
mod result;

use std::sync::Arc;
use std::time::Duration;

use nerve_compat::text::Utf8Decoder;
use nerve_process::capabilities::managed_process_enforcement;
use nerve_process::process::{
    ManagedProcess, OutputStream, RequestedOutputPolicy, RequestedPolicy,
};
use tokio::time::{Instant, sleep_until};
use tokio_util::sync::CancellationToken;

use crate::ToolError;
pub use capture::{Capture, Snapshot};
pub use result::{ProcessResult, build_result};

const FORCE_KILL_AFTER: Duration = Duration::from_secs(2);
/// The containment's own wall limit is only a guard behind the tool's.
const WALL_TIME_GUARD_MS: f64 = 3_000.0;
const LIVE_MAX_BYTES: usize = 8 * 1024;
const MIB: f64 = 1024.0 * 1024.0;

/// Receives live output: whole characters, at most 8 KiB at a time.
pub type OutputSink = Arc<dyn Fn(OutputStream, String) + Send + Sync>;

fn policy(
    memory_mib: f64,
    cores: f64,
    processes: f64,
    output_mib: f64,
    timeout_ms: Option<f64>,
) -> RequestedPolicy {
    RequestedPolicy {
        enforcement: Some(managed_process_enforcement().to_owned()),
        memory_bytes: Some(memory_mib * MIB),
        max_cpu_cores: Some(cores),
        max_processes: Some(processes),
        wall_time_ms: timeout_ms.map(|ms| ms + WALL_TIME_GUARD_MS),
        output: Some(RequestedOutputPolicy {
            queue_bytes: Some(MIB),
            batch_bytes: Some(256.0 * 1024.0),
            total_bytes: Some(output_mib * MIB),
            overflow: Some("terminate".to_owned()),
        }),
    }
}

pub fn bash_policy(timeout_ms: Option<f64>) -> RequestedPolicy {
    policy(4096.0, 4.0, 128.0, 256.0, timeout_ms)
}

pub fn python_policy(timeout_ms: f64) -> RequestedPolicy {
    policy(2048.0, 2.0, 64.0, 128.0, Some(timeout_ms))
}

/// The tool's words for how a process was stopped.
#[derive(Debug, Clone, Copy)]
pub struct Wording {
    /// Subject of the timeout message: `Python`.
    pub subject: &'static str,
    /// The error of a stopped call: `Python execution aborted.`
    pub aborted: &'static str,
}

/// How a process ended.
pub struct Closed {
    pub code: Option<i32>,
    pub signal: Option<String>,
    pub timed_out: bool,
    pub timeout_message: Option<String>,
    pub duration_ms: u64,
    pub output: Snapshot,
}

fn live(sink: &OutputSink, stream: OutputStream, mut text: &str) {
    while !text.is_empty() {
        let mut end = text.floor_char_boundary(LIVE_MAX_BYTES);
        if end == 0 {
            end = text.len();
        }
        sink(stream, text[..end].to_owned());
        text = &text[end..];
    }
}

fn kill(process: &ManagedProcess, signal: &str) -> Option<String> {
    process.terminate(signal).error
}

/// A dropped call must not leave its process behind.
struct Guard {
    process: ManagedProcess,
    armed: bool,
}

impl Drop for Guard {
    fn drop(&mut self) {
        if self.armed {
            self.process.terminate("SIGKILL");
        }
    }
}

/// Follows a spawned process to its end.
pub async fn run_to_end(
    process: ManagedProcess,
    cancel: &CancellationToken,
    timeout_seconds: Option<f64>,
    wording: Wording,
    sink: Option<&OutputSink>,
) -> Result<Closed, ToolError> {
    let mut guard = Guard {
        process,
        armed: true,
    };
    let process = &mut guard.process;
    let started = Instant::now();
    let mut capture = Capture::default();
    let mut decoders = [Utf8Decoder::new(), Utf8Decoder::new()];
    let timeout = timeout_seconds.filter(|seconds| *seconds > 0.0);
    // The next stop: at first the time limit, then the forced kill.
    let mut deadline = timeout.map(|seconds| started + Duration::from_secs_f64(seconds));
    let mut timed_out = false;
    loop {
        tokio::select! {
            biased;
            () = cancel.cancelled() => {
                let message = match kill(process, "SIGKILL") {
                    None => wording.aborted.to_owned(),
                    Some(_) => format!(
                        "{} after process termination failed.",
                        wording.aborted.trim_end_matches('.')
                    ),
                };
                return Err(ToolError::Cancelled { message });
            }
            () = sleep_until(deadline.unwrap_or(started)), if deadline.is_some() => {
                let force = timed_out || cfg!(windows);
                let failed = kill(process, if force { "SIGKILL" } else { "SIGTERM" });
                if let Some(error) = failed {
                    return Err(ToolError::message(format!(
                        "Failed to terminate {} process tree: {error}",
                        wording.subject
                    )));
                }
                timed_out = true;
                deadline = (!force).then(|| Instant::now() + FORCE_KILL_AFTER);
            }
            chunk = process.output.recv() => {
                let Some(chunk) = chunk else { break };
                if let Some(sink) = sink {
                    let decoder = &mut decoders[usize::from(chunk.stream == OutputStream::Stderr)];
                    live(sink, chunk.stream, &decoder.push(&chunk.data));
                }
                capture.push(chunk.stream, chunk.data);
            }
        }
    }
    let exit = process.closed().await.exit;
    guard.armed = false;
    if let Some(sink) = sink {
        for (decoder, stream) in decoders
            .iter_mut()
            .zip([OutputStream::Stdout, OutputStream::Stderr])
        {
            live(sink, stream, &decoder.finish());
        }
    }
    let timeout_message = timeout.map(|seconds| {
        format!(
            "{} timed out after {}s and {}.",
            wording.subject,
            nerve_compat::number::to_js_string(seconds),
            if timed_out {
                "was killed"
            } else {
                "was not killed"
            }
        )
    });
    Ok(Closed {
        code: exit.exit_code,
        signal: exit.signal,
        timed_out,
        timeout_message,
        duration_ms: nerve_compat::number::math_round(started.elapsed().as_secs_f64() * 1000.0)
            as u64,
        output: capture.snapshot(),
    })
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
