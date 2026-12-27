//! The caller's view of a spawned process: one ordered output channel, the root's
//! exit and the close of its output.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{Notify, mpsc, watch};
use tokio::time::Instant;

use super::manager::{self, Child, ManagedProcessEvents, SpawnOptions};
use super::{
    EnforcementEntry, ExitReason, ManagedTarget, OutputStats, OutputStream, RequestedPolicy,
    ResourcePolicy, TerminationResult,
};

const DETACH_QUIET: Duration = Duration::from_millis(250);
const DETACH_MAX_WAIT: Duration = Duration::from_millis(2_000);
/// More than the pipes and the reader can hold at the exit, besides the queue.
const DETACH_BACKLOG_BYTES: u64 = 4 * 1024 * 1024;
/// Model-visible: keep the bytes.
const DETACH_NOTICE: &str = "[Nerve: command exited; background processes still hold its output, later output is discarded]";
/// Chunks the consumer has not read yet, beyond the bounded queue behind them.
const CHANNEL_CHUNKS: usize = 4;

#[derive(Clone, Debug, Default)]
pub struct SpawnSpec {
    pub command: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    /// The complete environment; `None` inherits the server's.
    pub env: Option<HashMap<String, String>>,
    pub policy: RequestedPolicy,
    /// Close shortly after the root exits even if descendants still hold the output
    /// pipes. Later output is read and discarded; containment is kept.
    pub detach_output_after_exit: bool,
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct SpawnError(pub String);

#[derive(Debug)]
pub struct OutputChunk {
    pub stream: OutputStream,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessExit {
    pub exit_code: Option<i32>,
    /// `SIGKILL`, `SIGTERM`, `SIGINT` or `SIGHUP`.
    pub signal: Option<String>,
    pub reason: ExitReason,
}

#[derive(Clone, Debug)]
pub struct ProcessClosed {
    pub exit: ProcessExit,
    pub output_detached: bool,
    pub stats: OutputStats,
}

/// Dropping this handle never kills the process on Unix.
pub struct ManagedProcess {
    /// Both streams in arrival order. A slow reader slows the process down; a
    /// dropped receiver discards the rest.
    pub output: mpsc::Receiver<OutputChunk>,
    child: Arc<Child>,
    exited: watch::Receiver<Option<(ProcessExit, Instant)>>,
    closed: watch::Receiver<Option<ProcessClosed>>,
}

impl ManagedProcess {
    pub fn pid(&self) -> u32 {
        self.child.target().pid
    }

    pub fn target(&self) -> ManagedTarget {
        self.child.target()
    }

    pub fn enforcement(&self) -> &[EnforcementEntry] {
        self.child.enforcement()
    }

    pub fn terminate(&self, signal: &str) -> TerminationResult {
        self.child.terminate(signal)
    }

    /// The processes of the command's Job: the root and all it started that still
    /// run. Empty once the command has ended and its output is complete.
    #[cfg(windows)]
    pub fn process_ids(&self) -> std::io::Result<Vec<u32>> {
        self.child.process_ids()
    }

    /// The root process's exit. Output may still follow.
    pub fn exited(&self) -> impl Future<Output = ProcessExit> + Send + 'static {
        let mut exited = self.exited.clone();
        async move {
            match exited.wait_for(Option::is_some).await {
                Ok(value) => value.as_ref().map(|(exit, _)| exit.clone()),
                Err(_) => None,
            }
            .unwrap_or_else(lost)
        }
    }

    /// The root has exited and its output is complete (or detached). Read `output`
    /// meanwhile, or drop it: a full channel holds this back.
    pub fn closed(&self) -> impl Future<Output = ProcessClosed> + Send + 'static {
        let mut closed = self.closed.clone();
        async move {
            match closed.wait_for(Option::is_some).await {
                Ok(value) => value.clone(),
                Err(_) => None,
            }
            .unwrap_or_else(|| ProcessClosed {
                exit: lost(),
                output_detached: false,
                stats: OutputStats::default(),
            })
        }
    }
}

/// The runtime stopped before the process did.
fn lost() -> ProcessExit {
    ProcessExit {
        exit_code: None,
        signal: None,
        reason: ExitReason::Internal,
    }
}

/// Starts a contained process. Call inside a Tokio runtime.
pub fn spawn(spec: SpawnSpec) -> Result<ManagedProcess, SpawnError> {
    let policy = ResourcePolicy::normalize(spec.policy).map_err(SpawnError)?;
    let flood_bytes = (policy.output.queue_bytes as u64).saturating_add(DETACH_BACKLOG_BYTES);
    let ready = Arc::new(Notify::new());
    let (exit_sender, exited) = watch::channel(None);
    let events = {
        let ready = Arc::clone(&ready);
        ManagedProcessEvents::new(
            move || ready.notify_one(),
            || {},
            move |(code, signal, reason): (i32, String, ExitReason)| {
                let exit = ProcessExit {
                    exit_code: (code >= 0).then_some(code),
                    signal: signal.starts_with("SIG").then_some(signal),
                    reason,
                };
                let _ = exit_sender.send(Some((exit, Instant::now())));
            },
        )
    };
    let options = SpawnOptions {
        cwd: spec.cwd,
        env: spec.env,
        policy,
    };
    let child =
        Arc::new(manager::spawn(spec.command, spec.args, options, events).map_err(SpawnError)?);
    let (output_sender, output) = mpsc::channel(CHANNEL_CHUNKS);
    let (close_sender, closed) = watch::channel(None);
    tokio::spawn(deliver(Delivery {
        child: Arc::clone(&child),
        ready,
        exited: exited.clone(),
        output: Some(output_sender),
        closed: close_sender,
        detach: spec.detach_output_after_exit,
        flood_bytes,
    }));
    Ok(ManagedProcess {
        output,
        child,
        exited,
        closed,
    })
}

struct Delivery {
    child: Arc<Child>,
    ready: Arc<Notify>,
    exited: watch::Receiver<Option<(ProcessExit, Instant)>>,
    output: Option<mpsc::Sender<OutputChunk>>,
    closed: watch::Sender<Option<ProcessClosed>>,
    detach: bool,
    /// Delivered after the exit, this much is more than the root can have left behind.
    flood_bytes: u64,
}

async fn send(output: &mut Option<mpsc::Sender<OutputChunk>>, chunk: OutputChunk) {
    if let Some(sender) = output
        && sender.send(chunk).await.is_err()
    {
        *output = None;
    }
}

/// Moves queued output to the channel, decides when the process is closed, and
/// keeps draining afterwards so that descendants never block.
async fn deliver(mut delivery: Delivery) {
    let mut last_output = Instant::now();
    let mut closed = false;
    let mut after_exit = 0_u64;
    loop {
        let drained = delivery.child.drain_output(None);
        let delivered = !drained.events.is_empty();
        if delivered {
            last_output = Instant::now();
        }
        let bytes: u64 = drained
            .events
            .iter()
            .map(|event| event.data.len() as u64)
            .sum();
        for event in drained.events {
            let chunk = OutputChunk {
                stream: event.stream,
                data: event.data,
            };
            send(&mut delivery.output, chunk).await;
        }
        if delivery.exited.borrow().is_some() {
            after_exit = after_exit.saturating_add(bytes);
        }
        if drained.has_more {
            // A descendant that writes faster than the output is read never lets the
            // queue run empty.
            let flood = !closed
                && delivery.detach
                && after_exit > delivery.flood_bytes
                && delivery
                    .exited
                    .borrow()
                    .as_ref()
                    .is_some_and(|(_, at)| at.elapsed() >= DETACH_MAX_WAIT);
            if flood {
                let exit = delivery.exited.borrow().clone();
                if let Some((exit, _)) = exit {
                    close(&mut delivery, exit, true, drained.stats).await;
                    closed = true;
                }
            }
            continue;
        }
        let exit = delivery.exited.borrow().clone();
        let mut detach_at = None;
        if !closed && let Some((exit, exited_at)) = &exit {
            let quiet_at = last_output.max(*exited_at) + DETACH_QUIET;
            let cap = *exited_at + DETACH_MAX_WAIT;
            let now = Instant::now();
            let detached = !drained.pipes_closed
                && delivery.detach
                && (now >= cap || (!delivered && now >= quiet_at));
            if drained.pipes_closed || detached {
                close(&mut delivery, exit.clone(), detached, drained.stats).await;
                closed = true;
            } else if delivery.detach {
                detach_at = Some(quiet_at.min(cap));
            }
        }
        if drained.pipes_closed && (closed || delivery.exited.has_changed().is_err()) {
            return;
        }
        tokio::select! {
            () = delivery.ready.notified() => {}
            _ = delivery.exited.changed(), if exit.is_none() => {}
            () = tokio::time::sleep_until(detach_at.unwrap_or_else(Instant::now)),
                if detach_at.is_some() => {}
        }
    }
}

async fn close(delivery: &mut Delivery, exit: ProcessExit, detached: bool, stats: OutputStats) {
    let mut notice = String::new();
    let omitted = stats.total_omitted();
    if omitted > 0 {
        notice.push_str(&format!(
            "\n[{omitted} output bytes omitted by native process policy]\n"
        ));
    }
    if detached {
        notice.push_str(&format!("\n{DETACH_NOTICE}\n"));
    }
    if !notice.is_empty() {
        let chunk = OutputChunk {
            stream: OutputStream::Stderr,
            data: notice.into_bytes(),
        };
        send(&mut delivery.output, chunk).await;
    }
    // Ends the channel; draining goes on for a detached process.
    delivery.output = None;
    let _ = delivery.closed.send(Some(ProcessClosed {
        exit,
        output_detached: detached,
        stats,
    }));
}

#[cfg(test)]
#[path = "tests/handle.rs"]
mod tests;
