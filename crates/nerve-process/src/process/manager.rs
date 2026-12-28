use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

use crate::process::platform::{self as sys_process, ContainmentGuard};
use crate::process::{
    ActivePermit, EnforcementEntry, ExitReason, IngestResult, ManagedTarget, OutputDrain,
    OutputQueue, OutputStream, ResourcePolicy, TerminationMethod, TerminationResult,
};

#[derive(Clone, Debug)]
pub(crate) struct SpawnOptions {
    pub cwd: Option<String>,
    pub env: Option<HashMap<String, String>>,
    pub policy: ResourcePolicy,
}

pub(crate) struct ManagedProcessEvents {
    output_ready: Arc<dyn Fn() + Send + Sync>,
    output_closed: Arc<dyn Fn() + Send + Sync>,
    exit: Arc<dyn Fn((i32, String, ExitReason)) + Send + Sync>,
}

impl ManagedProcessEvents {
    pub fn new(
        output_ready: impl Fn() + Send + Sync + 'static,
        output_closed: impl Fn() + Send + Sync + 'static,
        exit: impl Fn((i32, String, ExitReason)) + Send + Sync + 'static,
    ) -> Self {
        Self {
            output_ready: Arc::new(output_ready),
            output_closed: Arc::new(output_closed),
            exit: Arc::new(exit),
        }
    }
}

struct ManagedState {
    target: ManagedTarget,
    exited: AtomicBool,
    containment_guard: Mutex<Option<ContainmentGuard>>,
    active_permit: Mutex<Option<ActivePermit>>,
    output: Arc<OutputQueue>,
    exit_reason: Mutex<Option<ExitReason>>,
    output_closed: Arc<dyn Fn() + Send + Sync>,
    output_released: AtomicBool,
}

impl ManagedState {
    fn mark_reason(&self, reason: ExitReason) {
        let mut current = self
            .exit_reason
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if current.is_none() {
            *current = Some(reason);
        }
    }

    fn terminate(&self, signal: &str, reason: Option<ExitReason>) -> TerminationResult {
        if let Some(reason) = reason {
            self.mark_reason(reason);
        }
        let guard = self
            .containment_guard
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(result) = guard
            .as_ref()
            .and_then(|guard| guard.terminate(&self.target, signal))
        {
            return result;
        }
        if self.exited.load(Ordering::Acquire) {
            return TerminationResult::not_attempted(TerminationMethod::None, None);
        }
        sys_process::terminate(&self.target, signal)
    }

    fn platform_exit_reason(&self) -> Option<ExitReason> {
        self.containment_guard
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .and_then(ContainmentGuard::exit_reason)
    }

    fn release_if_complete(&self) {
        if !self.output.is_complete() {
            return;
        }
        // Windows kills the tree through the job, so it stays at hand while the root
        // runs, even one that closed its output.
        let release = !cfg!(windows) || self.exited.load(Ordering::Acquire);
        let guard = release
            .then(|| {
                self.containment_guard
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .take()
            })
            .flatten();
        if let Some(guard) = guard {
            guard.release();
        }
        self.active_permit
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if !self.output_released.swap(true, Ordering::AcqRel) {
            (self.output_closed)();
        }
    }
}

pub(crate) struct Child {
    state: Arc<ManagedState>,
    enforcement: Vec<EnforcementEntry>,
    batch_bytes: usize,
}

impl Child {
    pub fn target(&self) -> ManagedTarget {
        self.state.target.clone()
    }

    pub fn terminate(&self, signal: &str) -> TerminationResult {
        self.state.terminate(signal, None)
    }

    #[cfg(windows)]
    pub fn process_ids(&self) -> std::io::Result<Vec<u32>> {
        let guard = self
            .state
            .containment_guard
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard
            .as_ref()
            .map_or_else(|| Ok(Vec::new()), ContainmentGuard::process_ids)
    }

    pub fn drain_output(&self, maximum: Option<usize>) -> OutputDrain {
        let drained = self
            .state
            .output
            .drain(maximum.unwrap_or(self.batch_bytes).max(1));
        if drained.pipes_closed && !drained.has_more {
            self.state.release_if_complete();
        }
        drained
    }

    pub fn enforcement(&self) -> &[EnforcementEntry] {
        &self.enforcement
    }
}

pub(crate) fn spawn(
    command: String,
    args: Vec<String>,
    options: SpawnOptions,
    events: ManagedProcessEvents,
) -> Result<Child, String> {
    let permit = ActivePermit::acquire()?;
    let runtime_handle = tokio::runtime::Handle::try_current()
        .map_err(|_| "Managed processes need a Tokio runtime".to_string())?;
    let output_callback = Arc::clone(&events.output_ready);
    let output = Arc::new(OutputQueue::new(options.policy.output.clone(), move || {
        output_callback();
    }));

    let mut process = Command::new(command);
    process
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(cwd) = options.cwd {
        process.current_dir(cwd);
    }
    if let Some(env) = options.env {
        process.env_clear().envs(env);
    }

    let (spawned, enforcement) = {
        let _entered = runtime_handle.enter();
        sys_process::spawn_contained(&mut process, &options.policy)?
    };
    let mut child = spawned.child;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let state = Arc::new(ManagedState {
        target: spawned.target,
        exited: AtomicBool::new(false),
        containment_guard: Mutex::new(Some(spawned.containment_guard)),
        active_permit: Mutex::new(Some(permit)),
        output,
        exit_reason: Mutex::new(None),
        output_closed: Arc::clone(&events.output_closed),
        output_released: AtomicBool::new(false),
    });

    match stdout {
        Some(stdout) => spawn_output_reader(
            &runtime_handle,
            stdout,
            OutputStream::Stdout,
            Arc::clone(&state),
        ),
        None => state.output.finish_stream(),
    }
    match stderr {
        Some(stderr) => spawn_output_reader(
            &runtime_handle,
            stderr,
            OutputStream::Stderr,
            Arc::clone(&state),
        ),
        None => state.output.finish_stream(),
    }

    if let Some(wall_time_ms) = options.policy.wall_time_ms {
        let weak_state = Arc::downgrade(&state);
        runtime_handle.spawn(async move {
            tokio::time::sleep(Duration::from_millis(wall_time_ms)).await;
            if let Some(state) = weak_state.upgrade()
                && !state.exited.load(Ordering::Acquire)
            {
                let _ = state.terminate("SIGKILL", Some(ExitReason::Timeout));
            }
        });
    }

    let wait_state = Arc::clone(&state);
    runtime_handle.spawn(async move {
        let result = match child.wait().await {
            Ok(status) => sys_process::exit_parts(status),
            Err(error) => {
                wait_state.mark_reason(ExitReason::Internal);
                (-1, error.to_string())
            }
        };
        wait_state.exited.store(true, Ordering::Release);
        let reason = wait_state
            .exit_reason
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .or_else(|| wait_state.platform_exit_reason())
            .unwrap_or(if result.1.is_empty() {
                ExitReason::Exited
            } else {
                ExitReason::Signal
            });
        // The output may have ended before the root did.
        if cfg!(windows) {
            wait_state.release_if_complete();
        }
        (events.exit)((result.0, result.1, reason));
    });

    Ok(Child {
        batch_bytes: options.policy.output.batch_bytes,
        state,
        enforcement,
    })
}

fn spawn_output_reader<R>(
    runtime_handle: &tokio::runtime::Handle,
    mut reader: R,
    stream: OutputStream,
    state: Arc<ManagedState>,
) where
    R: AsyncRead + Unpin + Send + 'static,
{
    runtime_handle.spawn(async move {
        let mut buffer = vec![0_u8; 16 * 1024];
        loop {
            match reader.read(&mut buffer).await {
                Ok(0) => break,
                Ok(length) => {
                    if matches!(
                        state.output.ingest(stream, buffer[..length].to_vec()).await,
                        IngestResult::Terminate
                    ) {
                        let _ = state.terminate("SIGKILL", Some(ExitReason::OutputLimit));
                    }
                }
                Err(_) => break,
            }
        }
        state.output.finish_stream();
    });
}
