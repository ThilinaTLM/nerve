//! Background commands of the agent: one capture file, readiness and cancellation.
//! `nerve-server` adapts this to `ShellHost` (tools) and `Processes` (core).

mod capture;
mod readiness;

pub(crate) use readiness::probe;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use nerve_process::process::{
    self, ExitReason, MEMORY_LIMIT_NOTICE, ManagedProcess, RequestedOutputPolicy, RequestedPolicy,
};
use nerve_process::shell::{PreparedShell, ShellLaunchContext, format_spawn_failure};
use tokio::sync::{mpsc, watch};

pub use capture::{PROCESS_DIAGNOSTIC_RESERVE_BYTES, PROCESS_OUTPUT_LIMIT_BYTES};
pub use readiness::{Readiness, ReadinessResult, ReadinessStatus};

use crate::ServiceError;

/// Both streams of a progress update are reported as they are written to the file.
pub type Progress = Arc<dyn Fn(nerve_process::process::OutputStream, String) + Send + Sync>;

const CANCEL_WAIT: Duration = Duration::from_secs(5);
const UNCONFIRMED: &str = "Process termination could not be confirmed";

pub struct StartCommand {
    /// The invocation the permission check saw.
    pub prepared: PreparedShell,
    pub artifact_dir: PathBuf,
    pub timeout: Option<Duration>,
    pub on_progress: Option<Progress>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CommandStatus {
    Completed,
    Failed,
    TimedOut,
    Cancelled,
}

impl CommandStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::TimedOut => "timed_out",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CommandExit {
    pub exit_code: Option<i32>,
    pub status: CommandStatus,
}

type Settled = Option<Result<CommandExit, ServiceError>>;
type TerminateRequest = (
    &'static str,
    tokio::sync::oneshot::Sender<Result<(), ServiceError>>,
);

struct Shared {
    process_ref: String,
    launch: ShellLaunchContext,
    output_file: PathBuf,
    cancelled: AtomicBool,
    exited: watch::Receiver<bool>,
    settled: watch::Receiver<Settled>,
    terminate: mpsc::UnboundedSender<TerminateRequest>,
}

/// A running or settled command. Dropping it leaves the process alone.
#[derive(Clone)]
pub struct BackgroundCommand(Arc<Shared>);

impl BackgroundCommand {
    /// The identity of the process; it cannot be reattached after a restart.
    pub fn process_ref(&self) -> &str {
        &self.0.process_ref
    }

    pub fn launch(&self) -> &ShellLaunchContext {
        &self.0.launch
    }

    /// Both streams in arrival order; the only capture file.
    pub fn output_file(&self) -> &Path {
        &self.0.output_file
    }

    /// Resolves once the process closed and the capture file is complete.
    pub async fn wait(&self) -> Result<CommandExit, ServiceError> {
        let mut settled = self.0.settled.clone();
        match settled.wait_for(Option::is_some).await {
            Ok(value) => value.clone().unwrap_or_else(|| Err(stopped())),
            Err(_) => Err(stopped()),
        }
    }

    pub fn has_settled(&self) -> bool {
        self.0.settled.borrow().is_some()
    }

    async fn root_exited(&self, limit: Duration) -> bool {
        let mut exited = self.0.exited.clone();
        tokio::time::timeout(limit, exited.wait_for(|exited| *exited))
            .await
            .is_ok()
    }

    async fn signal(&self, signal: &'static str) -> Result<(), ServiceError> {
        let (reply, answer) = tokio::sync::oneshot::channel();
        if self.0.terminate.send((signal, reply)).is_err() {
            return Ok(());
        }
        answer.await.unwrap_or(Ok(()))
    }

    /// SIGTERM, then SIGKILL after 5 s. After the root exited it only waits, so that
    /// daemons the command left behind survive.
    pub async fn cancel(&self) -> Result<(), ServiceError> {
        if *self.0.exited.borrow() {
            self.wait().await?;
            return Ok(());
        }
        self.0.cancelled.store(true, Ordering::Release);
        self.signal("SIGTERM").await?;
        if !self.root_exited(CANCEL_WAIT).await {
            self.signal("SIGKILL").await?;
            if !self.root_exited(CANCEL_WAIT).await {
                return Err(ServiceError::internal(UNCONFIRMED));
            }
        }
        self.wait().await?;
        Ok(())
    }
}

fn stopped() -> ServiceError {
    ServiceError::internal("The process host stopped before the command did")
}

/// The commands started by this daemon.
#[derive(Clone, Default)]
pub struct ProcessHost {
    active: Arc<Mutex<HashMap<String, BackgroundCommand>>>,
}

impl ProcessHost {
    pub fn new() -> Self {
        Self::default()
    }

    /// Only processes of this daemon run; others are reported lost by the caller.
    pub fn reattach(&self, process_ref: &str) -> Option<BackgroundCommand> {
        self.lock().get(process_ref).cloned()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, BackgroundCommand>> {
        self.active.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts an admitted invocation; nothing is looked up again.
    pub async fn start(&self, input: StartCommand) -> Result<BackgroundCommand, ServiceError> {
        tokio::fs::create_dir_all(&input.artifact_dir).await?;
        let output_file = input.artifact_dir.join("output.txt");
        let file = tokio::fs::File::create(&output_file).await?;
        let launch = input.prepared.launch().clone();
        let spec = input.prepared.spawn_spec(
            RequestedPolicy {
                low_priority: true,
                wall_time_ms: input.timeout.map(|limit| limit.as_millis() as f64),
                output: Some(RequestedOutputPolicy {
                    queue_bytes: None,
                    batch_bytes: None,
                    total_bytes: Some(PROCESS_OUTPUT_LIMIT_BYTES as f64),
                    overflow: Some("truncate".to_string()),
                }),
                ..Default::default()
            },
            // Daemons the command starts may hold the pipes for ever.
            true,
        );
        // The binding this replaces reported every spawn failure with this code.
        let child = process::spawn(spec).map_err(|_| {
            ServiceError::internal(format_spawn_failure(
                &launch,
                Some("GenericFailure"),
                None,
                None,
            ))
        })?;
        Ok(self.supervise(child, launch, output_file, file, input.on_progress))
    }

    fn supervise(
        &self,
        mut child: ManagedProcess,
        launch: ShellLaunchContext,
        output_file: PathBuf,
        file: tokio::fs::File,
        on_progress: Option<Progress>,
    ) -> BackgroundCommand {
        let process_ref = child.target().identity;
        let (exited_sender, exited) = watch::channel(false);
        let (settled_sender, settled) = watch::channel(None);
        let (terminate, mut requests) = mpsc::unbounded_channel::<TerminateRequest>();
        let command = BackgroundCommand(Arc::new(Shared {
            process_ref: process_ref.clone(),
            launch: launch.clone(),
            output_file,
            cancelled: AtomicBool::new(false),
            exited,
            settled,
            terminate,
        }));
        self.lock().insert(process_ref.clone(), command.clone());

        let root_exit = child.exited();
        let closed = child.closed();
        let output = std::mem::replace(&mut child.output, mpsc::channel(1).1);
        let cancelled = Arc::downgrade(&command.0);
        let active = Arc::clone(&self.active);
        // Owns the process handle, so that signals never wait behind output writes.
        let control = tokio::spawn(async move {
            tokio::pin!(root_exit);
            let mut running = true;
            loop {
                tokio::select! {
                    _ = &mut root_exit, if running => {
                        running = false;
                        let _ = exited_sender.send(true);
                    }
                    request = requests.recv() => {
                        let Some((signal, reply)) = request else { return };
                        let result = child.terminate(signal);
                        let _ = reply.send(if result.terminated {
                            Ok(())
                        } else {
                            Err(ServiceError::internal(
                                result.error.unwrap_or_else(|| UNCONFIRMED.to_string()),
                            ))
                        });
                    }
                }
            }
        });
        tokio::spawn(async move {
            let mut capture = capture::Capture::new(file, launch.manager.is_some(), on_progress);
            let drained = capture.drain(output).await;
            let exit = closed.await;
            let cancelled = cancelled
                .upgrade()
                .is_some_and(|shared| shared.cancelled.load(Ordering::Acquire));
            let diagnostic = (launch.manager.is_some()
                && !cancelled
                && !matches!(exit.exit.reason, ExitReason::Timeout | ExitReason::Internal)
                && exit.exit.exit_code.is_some_and(|code| code != 0))
            .then(|| nerve_process::shell::format_project_shell_failure(&launch));
            let notice = exit
                .exit
                .reason
                .is_memory_limit()
                .then(|| format!("\n{MEMORY_LIMIT_NOTICE}\n"));
            let diagnostic = match (notice, diagnostic) {
                (Some(notice), Some(text)) => Some(notice + text.as_str()),
                (notice, text) => notice.or(text),
            };
            let written = match drained {
                Ok(()) => capture.finish(diagnostic).await,
                Err(error) => Err(error),
            };
            let result = written.map_err(ServiceError::from).map(|()| CommandExit {
                exit_code: exit.exit.exit_code,
                status: if cancelled {
                    CommandStatus::Cancelled
                } else if exit.exit.reason == ExitReason::Timeout {
                    CommandStatus::TimedOut
                } else if exit.exit.exit_code == Some(0) {
                    CommandStatus::Completed
                } else {
                    CommandStatus::Failed
                },
            });
            active
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&process_ref);
            let _ = settled_sender.send(Some(result));
            drop(control);
        });
        command
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
