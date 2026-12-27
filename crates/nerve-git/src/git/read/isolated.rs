//! The parent of the isolated reader: two helpers at once, sixteen waiting, one
//! deadline. A read settles only after its whole process tree has closed.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use nerve_process::process::{
    ExitReason, ManagedProcess, OutputStream, RequestedOutputPolicy, SpawnSpec, spawn,
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::{Instant, sleep_until};
use tokio_util::sync::CancellationToken;

use super::protocol::{
    Identity, OUTPUT_BYTES, STDERR_BYTES, isolated_error, parse_frame, serialize_input,
};
use crate::cli::KillOnDrop;
use crate::git::project::{ProjectSnapshot, Repository};
use crate::git::{ErrorDetail, ErrorKind};

const TIMEOUT: Duration = Duration::from_secs(30);
const MAX_TIMEOUT: Duration = Duration::from_secs(120);
const TERMINATION_GRACE: Duration = Duration::from_millis(100);
const MAX_ACTIVE: usize = 2;
const MAX_WAITING: usize = 16;

static ACTIVE: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(MAX_ACTIVE)));
static WAITING: AtomicUsize = AtomicUsize::new(0);

/// The command that runs [`super::run_reader_child`]; the input is appended.
#[derive(Clone, Debug)]
pub struct ReaderLaunch {
    pub program: String,
    pub args: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct IsolatedOptions {
    pub include_ignored: bool,
    pub timeout: Option<Duration>,
}

pub struct IsolatedReader {
    launch: ReaderLaunch,
    closed: CancellationToken,
    pending: tokio_util::task::task_tracker::TaskTracker,
}

fn deadline_error() -> ErrorDetail {
    ErrorDetail::new(
        ErrorKind::Io,
        "Isolated Git read exceeded its deadline.",
        false,
    )
}

fn cancelled() -> ErrorDetail {
    isolated_error(ErrorKind::Cancelled, false)
}

struct Waiter;

impl Drop for Waiter {
    fn drop(&mut self) {
        WAITING.fetch_sub(1, Ordering::AcqRel);
    }
}

async fn permit(
    cancel: &CancellationToken,
    deadline: Instant,
) -> Result<OwnedSemaphorePermit, ErrorDetail> {
    if let Ok(permit) = Arc::clone(&ACTIVE).try_acquire_owned() {
        return Ok(permit);
    }
    let previous = WAITING.fetch_add(1, Ordering::AcqRel);
    let _waiter = Waiter;
    if previous >= MAX_WAITING {
        return Err(isolated_error(ErrorKind::LimitExceeded, true));
    }
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(cancelled()),
        () = sleep_until(deadline) => Err(deadline_error()),
        permit = Arc::clone(&ACTIVE).acquire_owned() => permit.map_err(|_| cancelled()),
    }
}

impl IsolatedReader {
    pub fn new(launch: ReaderLaunch) -> Self {
        Self {
            launch,
            closed: CancellationToken::new(),
            pending: tokio_util::task::task_tracker::TaskTracker::new(),
        }
    }

    pub async fn read(
        &self,
        repository: &Repository,
        options: IsolatedOptions,
        cancel: &CancellationToken,
    ) -> Result<ProjectSnapshot, ErrorDetail> {
        self.pending
            .track_future(self.run(repository, options, cancel))
            .await
    }

    /// Cancels every read and waits for the helpers to be gone.
    pub async fn close(&self) {
        self.closed.cancel();
        self.pending.close();
        self.pending.wait().await;
    }

    async fn run(
        &self,
        repository: &Repository,
        options: IsolatedOptions,
        cancel: &CancellationToken,
    ) -> Result<ProjectSnapshot, ErrorDetail> {
        if self.closed.is_cancelled() || cancel.is_cancelled() {
            return Err(cancelled());
        }
        let timeout = options.timeout.unwrap_or(TIMEOUT);
        if timeout.is_zero() || timeout > MAX_TIMEOUT {
            return Err(isolated_error(ErrorKind::InvalidInput, false));
        }
        let input = serialize_input(repository, options.include_ignored)?;
        let combined = cancel.child_token();
        let deadline = Instant::now() + timeout;
        let helper = async {
            let _permit = permit(&combined, deadline).await?;
            if combined.is_cancelled() {
                return Err(cancelled());
            }
            self.helper(repository, input, &combined, deadline).await
        };
        tokio::pin!(helper);
        tokio::select! {
            biased;
            () = self.closed.cancelled() => {
                combined.cancel();
                helper.await.and(Err(cancelled()))
            }
            result = &mut helper => result,
        }
    }

    async fn helper(
        &self,
        repository: &Repository,
        input: String,
        cancel: &CancellationToken,
        deadline: Instant,
    ) -> Result<ProjectSnapshot, ErrorDetail> {
        let mut args = self.launch.args.clone();
        args.push(input);
        let wall_time = deadline.saturating_duration_since(Instant::now())
            + TERMINATION_GRACE
            + Duration::from_secs(3);
        let mut policy = crate::cli::policy(wall_time);
        policy.output = Some(RequestedOutputPolicy {
            queue_bytes: Some(256.0 * 1024.0),
            batch_bytes: Some(64.0 * 1024.0),
            total_bytes: Some((OUTPUT_BYTES + STDERR_BYTES) as f64),
            overflow: Some("terminate".to_string()),
        });
        let process = spawn(SpawnSpec {
            command: self.launch.program.clone(),
            args,
            cwd: Some(repository.work_dir.clone()),
            env: None,
            policy,
            detach_output_after_exit: false,
        })
        .map_err(|_| isolated_error(ErrorKind::Internal, false))?;
        let mut guard = KillOnDrop(Some(process));
        let Some(process) = guard.0.as_mut() else {
            return Err(isolated_error(ErrorKind::Internal, false));
        };
        let result = drive(process, &Identity::of(repository), cancel, deadline).await;
        guard.0 = None;
        result
    }
}

/// How the helper's leader ended without being asked to.
fn unexpected(reason: ExitReason) -> ErrorDetail {
    match reason {
        ExitReason::Timeout => deadline_error(),
        ExitReason::Exited | ExitReason::Signal | ExitReason::Internal => {
            isolated_error(ErrorKind::Internal, false)
        }
        _ => isolated_error(ErrorKind::LimitExceeded, false),
    }
}

#[derive(Default)]
struct Helper {
    stopping: bool,
    kill_at: Option<Instant>,
    failure: Option<ErrorDetail>,
}

impl Helper {
    fn stop(&mut self, process: &ManagedProcess, cause: Option<ErrorDetail>) {
        if self.failure.is_none() {
            self.failure = cause;
        }
        if !self.stopping {
            self.stopping = true;
            process.terminate("SIGTERM");
            self.kill_at = Some(Instant::now() + TERMINATION_GRACE);
        }
    }
}

/// Reads the single frame and stops the tree. Never settles on the frame, a
/// failure or the leader's exit alone: the permit covers the whole lifecycle.
async fn drive(
    process: &mut ManagedProcess,
    expected: &Identity,
    cancel: &CancellationToken,
    deadline: Instant,
) -> Result<ProjectSnapshot, ErrorDetail> {
    let exited = process.exited();
    tokio::pin!(exited);
    let mut leader_gone = false;
    let mut state = Helper::default();
    let mut stdout = Vec::new();
    let (mut stdout_bytes, mut stderr_bytes) = (0_usize, 0_usize);
    let mut snapshot = None;
    let mut frame_seen = false;
    loop {
        tokio::select! {
            biased;
            () = cancel.cancelled(), if !state.stopping => {
                state.stop(process, Some(cancelled()));
            }
            () = sleep_until(deadline), if !state.stopping => {
                state.stop(process, Some(deadline_error()));
            }
            () = sleep_until(state.kill_at.unwrap_or(deadline)), if state.kill_at.is_some() => {
                process.terminate("SIGKILL");
                state.kill_at = None;
            }
            chunk = process.output.recv() => {
                let Some(chunk) = chunk else { break };
                match chunk.stream {
                    OutputStream::Stderr => {
                        stderr_bytes += chunk.data.len();
                        if stderr_bytes > STDERR_BYTES {
                            state.stop(process, Some(isolated_error(ErrorKind::LimitExceeded, false)));
                        }
                    }
                    OutputStream::Stdout => {
                        stdout_bytes += chunk.data.len();
                        if stdout_bytes > OUTPUT_BYTES {
                            state.stop(process, Some(isolated_error(ErrorKind::LimitExceeded, false)));
                        } else if state.failure.is_none() {
                            if frame_seen {
                                state.stop(process, Some(isolated_error(ErrorKind::Corrupt, false)));
                                continue;
                            }
                            stdout.extend_from_slice(&chunk.data);
                            if let Some(end) = stdout.iter().position(|byte| *byte == b'\n') {
                                if end + 1 != stdout.len() {
                                    state.stop(process, Some(isolated_error(ErrorKind::Corrupt, false)));
                                    continue;
                                }
                                frame_seen = true;
                                match parse_frame(&stdout, expected) {
                                    Ok(value) => {
                                        snapshot = Some(value);
                                        state.stop(process, None);
                                    }
                                    Err(error) => state.stop(process, Some(error)),
                                }
                            }
                        }
                    }
                }
            }
            // After the output, so a frame written just before the exit counts.
            exit = &mut exited, if !leader_gone => {
                leader_gone = true;
                if !state.stopping {
                    state.stop(process, Some(unexpected(exit.reason)));
                }
            }
        }
    }
    let closed = process.closed().await;
    let mut failure = state.failure;
    if closed.stats.omitted.iter().sum::<u64>() > 0
        || !matches!(
            closed.exit.reason,
            ExitReason::Exited | ExitReason::Signal | ExitReason::Internal | ExitReason::Timeout
        )
    {
        failure.get_or_insert_with(|| isolated_error(ErrorKind::LimitExceeded, false));
    }
    if closed.exit.reason == ExitReason::Timeout {
        failure.get_or_insert_with(deadline_error);
    }
    if cancel.is_cancelled() {
        failure.get_or_insert_with(cancelled);
    }
    if let Some(failure) = failure {
        return Err(failure);
    }
    snapshot
        .filter(|_| state.stopping)
        .ok_or_else(|| isolated_error(ErrorKind::Internal, false))
}

#[cfg(test)]
#[path = "tests/isolated.rs"]
mod tests;
