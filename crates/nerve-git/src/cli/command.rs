use std::path::Path;
use std::time::Duration;

use nerve_process::capabilities::managed_process_enforcement;
use nerve_process::process::{
    ExitReason, ManagedProcess, OutputStream, RequestedOutputPolicy, RequestedPolicy, SpawnSpec,
    spawn,
};
use tokio::time::{Instant, sleep_until};
use tokio_util::sync::CancellationToken;

use super::{GitCommandError, GitError, GitProgress, ProgressParser};

pub const COMMAND_TIMEOUT: Duration = Duration::from_secs(20);
/// Network commands fail after this long without any output.
pub const NETWORK_INACTIVITY: Duration = Duration::from_secs(120);
pub const NETWORK_DEADLINE: Duration = Duration::from_secs(30 * 60);
/// From SIGTERM to SIGKILL, for the whole process tree.
pub const TERMINATION_GRACE: Duration = Duration::from_secs(3);
/// Per stream; more kills the command.
pub const MAX_BUFFER: usize = 16 * 1024 * 1024;

const MIB: f64 = 1024.0 * 1024.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    Git,
    Gh,
}

impl Program {
    pub fn name(self) -> &'static str {
        match self {
            Self::Git => "git",
            Self::Gh => "gh",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CommandOptions {
    pub network: bool,
    /// Merged over the server's environment, which is otherwise passed unchanged.
    pub env: Vec<(String, String)>,
    /// The ceiling of a multi-step workflow, shared by all its commands.
    pub deadline: Option<Instant>,
    pub timeout: Option<Duration>,
    pub inactivity: Option<Duration>,
    pub termination_grace: Option<Duration>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandOutput {
    pub stdout: String,
    pub stderr: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Failure {
    Timeout,
    Overflow,
    Cancelled,
}

/// Kills the tree if the caller abandons the command.
pub(crate) struct KillOnDrop(pub(crate) Option<ManagedProcess>);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        if let Some(process) = &self.0 {
            process.terminate("SIGKILL");
        }
    }
}

pub(crate) fn policy(wall_time: Duration) -> RequestedPolicy {
    RequestedPolicy {
        enforcement: Some(managed_process_enforcement().to_string()),
        low_priority: false,
        memory_bytes: Some(1024.0 * MIB),
        max_cpu_cores: Some(2.0),
        max_processes: Some(32.0),
        wall_time_ms: Some(wall_time.as_millis() as f64),
        output: Some(RequestedOutputPolicy {
            queue_bytes: Some(MIB),
            batch_bytes: Some(MIB / 4.0),
            total_bytes: Some(32.0 * MIB),
            overflow: Some("terminate".to_string()),
        }),
    }
}

/// Windows gives each command a console that nobody sees, so a question asked
/// there would wait until the timeout. git and ssh are told to fail instead.
/// Git Credential Manager's window still opens, and so does the user's own
/// `SSH_ASKPASS` program.
fn prompt_environment(windows: bool, has: impl Fn(&str) -> bool) -> Vec<(String, String)> {
    if !windows {
        return Vec::new();
    }
    let mut env = vec![("GIT_TERMINAL_PROMPT", "0")];
    // ssh then asks only its askpass program, and fails when that one does.
    if !has("SSH_ASKPASS") {
        env.push(("SSH_ASKPASS", "false"));
    }
    if !has("SSH_ASKPASS_REQUIRE") {
        env.push(("SSH_ASKPASS_REQUIRE", "force"));
    }
    env.into_iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

/// Runs one command to the end: it returns only after the process tree's pipes
/// closed, also after a timeout or a cancel. stdin is null.
pub async fn run_command(
    program: Program,
    cwd: &Path,
    args: &[String],
    options: &CommandOptions,
    cancel: &CancellationToken,
    progress: Option<&(dyn Fn(GitProgress) + Send + Sync)>,
) -> Result<CommandOutput, GitError> {
    if cancel.is_cancelled() {
        return Err(GitError::Cancelled);
    }
    let command = format!("{} {}", program.name(), args.join(" "));
    let fail =
        |message: String, stdout: String| GitCommandError::new(&command, None, message, stdout);
    let timed_out = |message: String, stdout: String| {
        let mut error = fail(message, stdout);
        error.category = Some(super::FailureCategory::Timeout);
        error
    };
    let now = Instant::now();
    let mut timeout = options.timeout.unwrap_or(if options.network {
        NETWORK_DEADLINE
    } else {
        COMMAND_TIMEOUT
    });
    if let Some(deadline) = options.deadline {
        if deadline <= now {
            return Err(timed_out(
                "Git command timed out at the operation deadline.".to_string(),
                String::new(),
            )
            .into());
        }
        timeout = timeout.min((deadline - now).max(Duration::from_millis(1)));
    }
    let mut added = prompt_environment(cfg!(windows), |name| std::env::var_os(name).is_some());
    added.extend(options.env.iter().cloned());
    let env = (!added.is_empty()).then(|| {
        std::env::vars_os()
            .map(|(name, value)| {
                (
                    name.to_string_lossy().into_owned(),
                    value.to_string_lossy().into_owned(),
                )
            })
            .chain(added)
            .collect()
    });
    let process = spawn(SpawnSpec {
        command: program.name().to_string(),
        args: args.to_vec(),
        cwd: Some(cwd.to_string_lossy().into_owned()),
        env,
        policy: policy(timeout + TERMINATION_GRACE + Duration::from_secs(3)),
        detach_output_after_exit: false,
    })
    .map_err(|error| fail(error.0, String::new()))?;
    let mut guard = KillOnDrop(Some(process));
    let Some(process) = guard.0.as_mut() else {
        return Err(GitError::Other("Git process is missing".to_string()));
    };

    let inactivity = options.inactivity.unwrap_or(NETWORK_INACTIVITY);
    let grace = options.termination_grace.unwrap_or(TERMINATION_GRACE);
    let timeout_at = now + timeout;
    let mut inactive_at = now + inactivity;
    let mut kill_at: Option<Instant> = None;
    let mut failure: Option<Failure> = None;
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let (mut stdout_bytes, mut stderr_bytes) = (0_usize, 0_usize);
    let mut parser = ProgressParser::default();

    let terminate = |process: &ManagedProcess,
                     failure: &mut Option<Failure>,
                     kill_at: &mut Option<Instant>,
                     reason: Failure| {
        if failure.is_none() {
            *failure = Some(reason);
            process.terminate("SIGTERM");
            *kill_at = Some(Instant::now() + grace);
        }
    };
    loop {
        tokio::select! {
            biased;
            () = cancel.cancelled(), if failure.is_none() => {
                terminate(process, &mut failure, &mut kill_at, Failure::Cancelled);
            }
            () = sleep_until(timeout_at), if failure.is_none() => {
                terminate(process, &mut failure, &mut kill_at, Failure::Timeout);
            }
            () = sleep_until(inactive_at), if options.network && failure.is_none() => {
                terminate(process, &mut failure, &mut kill_at, Failure::Timeout);
            }
            () = sleep_until(kill_at.unwrap_or(timeout_at)), if kill_at.is_some() => {
                process.terminate("SIGKILL");
                kill_at = None;
            }
            chunk = process.output.recv() => {
                let Some(chunk) = chunk else { break };
                inactive_at = Instant::now() + inactivity;
                let (buffer, bytes) = match chunk.stream {
                    OutputStream::Stdout => (&mut stdout, &mut stdout_bytes),
                    OutputStream::Stderr => {
                        if let Some(report) = progress {
                            parser.push(&chunk.data, report);
                        }
                        (&mut stderr, &mut stderr_bytes)
                    }
                };
                *bytes += chunk.data.len();
                if *bytes > MAX_BUFFER {
                    terminate(process, &mut failure, &mut kill_at, Failure::Overflow);
                } else {
                    buffer.extend_from_slice(&chunk.data);
                }
            }
        }
    }
    let closed = process.closed().await;
    guard.0 = None;

    let failure = failure.or(match closed.exit.reason {
        ExitReason::Timeout => Some(Failure::Timeout),
        ExitReason::OutputLimit => Some(Failure::Overflow),
        _ => None,
    });
    let stdout = String::from_utf8_lossy(&stdout).into_owned();
    let stderr = String::from_utf8_lossy(&stderr).into_owned();
    match failure {
        Some(Failure::Cancelled) => return Err(GitError::Cancelled),
        Some(Failure::Timeout) => {
            return Err(timed_out(
                format!(
                    "Git command timed out (deadline {}ms; network inactivity {}ms).",
                    timeout.as_millis(),
                    inactivity.as_millis()
                ),
                stdout,
            )
            .into());
        }
        Some(Failure::Overflow) => {
            return Err(fail(
                format!("Git command output exceeded {MAX_BUFFER} bytes."),
                stdout,
            )
            .into());
        }
        None => {}
    }
    if closed.exit.exit_code != Some(0) {
        let detail = if !stderr.is_empty() {
            stderr
        } else if let Some(signal) = &closed.exit.signal {
            format!("{command} terminated by {signal}")
        } else {
            let code = closed
                .exit
                .exit_code
                .map_or_else(|| "null".to_string(), |code| code.to_string());
            format!("{command} exited with code {code}")
        };
        return Err(GitCommandError::new(&command, closed.exit.exit_code, detail, stdout).into());
    }
    Ok(CommandOutput { stdout, stderr })
}

#[cfg(test)]
#[path = "tests/command.rs"]
mod tests;
