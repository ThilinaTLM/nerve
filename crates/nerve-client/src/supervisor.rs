//! Supervising the daemon this app started, after the Electron shell's
//! `DaemonSupervisor` (`desktop-shell/src/daemon/supervisor.ts`).
//!
//! One thread owns the process. It waits until the daemon answers
//! `/api/health`, restarts it when it exits (backoff 0.5, 1, 2, 5, 10 s, at
//! most [`MAX_RESTART_ATTEMPTS`] in a row; a minute of uptime resets the
//! count), writes a crash report to `<home>/crashes` for every unexpected
//! exit or startup failure, and restarts on request. When the attempts run
//! out it reports [`DaemonState::Failed`] and waits for [`Supervisor::restart`].
//!
//! A running daemon is also checked every 5 s. After 3 failed checks in a row
//! it captures a Node diagnostic report (SIGUSR2), writes a `healthFailure`
//! crash report, checks once more and restarts the daemon if it still does
//! not answer. Failed checks do not count while the server last reported
//! `starting` or `upgrading`: it may be busy migrating rather than hung.
//!
//! It never touches a daemon it did not start: when the daemon exits because
//! another process owns the home (it won the startup race), the supervisor
//! reports [`DaemonState::Adopted`] and stops; the client connects to the
//! winner.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ExitStatus};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use futures::channel::mpsc as fmpsc;
use serde_json::json;

use crate::daemon::{DaemonLaunch, HealthCheck, check_health, is_healthy, spawn, stop_scope};
use crate::daemon_state::{DaemonState, MAX_RESTART_ATTEMPTS};
use crate::discovery::DaemonTarget;

const RESTART_BACKOFF_MS: [u64; 5] = [500, 1000, 2000, 5000, 10_000];
/// Uptime after which a crash starts a fresh restart budget.
const HEALTHY_RESET: Duration = Duration::from_secs(60);
const READY_POLL: Duration = Duration::from_millis(200);
const RUNNING_POLL: Duration = Duration::from_millis(250);
const DEFAULT_READINESS_TIMEOUT: Duration = Duration::from_secs(60);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);
const OUTPUT_LINES: usize = 200;
const HEALTH_POLL: Duration = Duration::from_secs(5);
/// Failed health checks in a row that make a running daemon unhealthy.
const UNHEALTHY_THRESHOLD: usize = 3;
const DIAGNOSTIC_TIMEOUT: Duration = Duration::from_secs(5);
const DIAGNOSTIC_POLL: Duration = Duration::from_millis(100);
/// Daemon output codes meaning another live process owns the home.
const HOME_OWNED_ELSEWHERE_CODES: [&str; 2] = ["DAEMON_LEASE_CONFLICT", "STORAGE_HOME_LOCKED"];

enum Command {
    Restart,
}

/// A handle to the supervisor thread. Dropping every handle leaves the
/// daemon running until this process exits (its stdin then closes).
#[derive(Clone)]
pub struct Supervisor {
    commands: Sender<Command>,
}

impl Supervisor {
    pub(crate) fn start(
        target: DaemonTarget,
        launch: DaemonLaunch,
    ) -> Result<(Self, fmpsc::UnboundedReceiver<DaemonState>)> {
        let (commands, command_rx) = std::sync::mpsc::channel();
        let (states, state_rx) = fmpsc::unbounded();
        std::thread::Builder::new()
            .name("nerve-daemon".into())
            .spawn(move || {
                Run {
                    target,
                    launch,
                    commands: command_rx,
                    states,
                    generation: 0,
                }
                .run()
            })
            .context("spawning the daemon supervisor")?;
        Ok((Self { commands }, state_rx))
    }

    /// Stops the daemon gracefully and starts it again with a fresh restart
    /// budget; after [`DaemonState::Failed`], tries again.
    pub fn restart(&self) {
        let _ = self.commands.send(Command::Restart);
    }
}

/// The backoff before a 1-based restart attempt.
pub fn restart_backoff(attempt: u32) -> Duration {
    let ix = (attempt.max(1) as usize - 1).min(RESTART_BACKOFF_MS.len() - 1);
    Duration::from_millis(RESTART_BACKOFF_MS[ix])
}

fn readiness_timeout(configured: Option<Duration>) -> Duration {
    std::env::var("NERVE_DAEMON_STARTUP_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|ms| *ms > 0)
        .map(Duration::from_millis)
        .or(configured)
        .unwrap_or(DEFAULT_READINESS_TIMEOUT)
}

/// The last lines of the daemon's stdout and stderr.
#[derive(Clone, Default)]
struct Output(Arc<Mutex<VecDeque<String>>>);

impl Output {
    fn push(&self, line: String) {
        let mut lines = self.0.lock().unwrap_or_else(|e| e.into_inner());
        lines.push_back(line);
        while lines.len() > OUTPUT_LINES {
            lines.pop_front();
        }
    }

    fn tail(&self) -> String {
        let lines = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if lines.is_empty() {
            "(no output)".into()
        } else {
            lines.iter().cloned().collect::<Vec<_>>().join("\n")
        }
    }

    /// Copies a stream to this process's stderr (the console stays useful
    /// in development) and into the tail.
    fn capture(&self, stream: impl Read + Send + 'static, name: &'static str) {
        let output = self.clone();
        let _ = std::thread::Builder::new()
            .name(format!("nerve-daemon-{name}"))
            .spawn(move || {
                let mut reader = BufReader::new(stream);
                let mut buf = Vec::new();
                while reader.read_until(b'\n', &mut buf).is_ok_and(|n| n > 0) {
                    let _ = std::io::stderr().write_all(&buf);
                    let line = String::from_utf8_lossy(&buf).trim_end().to_string();
                    if !line.trim().is_empty() {
                        output.push(format!("[{name}] {line}"));
                    }
                    buf.clear();
                }
            });
    }
}

pub(crate) fn is_home_owned_elsewhere(output: &str) -> bool {
    HOME_OWNED_ELSEWHERE_CODES
        .iter()
        .any(|code| output.contains(code))
}

/// The start of a message about a home the server cannot open (contracts'
/// `HomeAdmissionError`), then the kind and `]`.
const ADMISSION: &str = "[NERVE_HOME_ADMISSION:";

/// The daemon's refusal of its home, from the marker to the end of the line.
fn admission_refusal(output: &str) -> Option<&str> {
    let start = output.find(ADMISSION)?;
    output[start..].lines().next()
}

/// A running daemon process.
struct Process {
    child: Child,
    stdin: Option<ChildStdin>,
    unit: Option<String>,
    output: Output,
    started: Instant,
}

impl Process {
    fn exited(&mut self) -> Option<ExitStatus> {
        let status = self.child.try_wait().ok().flatten()?;
        if let Some(unit) = self.unit.take() {
            stop_scope(&unit);
        }
        Some(status)
    }

    /// Closes stdin (a graceful shutdown), then kills after
    /// [`SHUTDOWN_TIMEOUT`].
    fn stop(&mut self) {
        self.stdin.take();
        let deadline = Instant::now() + SHUTDOWN_TIMEOUT;
        while Instant::now() < deadline {
            if self.exited().is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        tracing::warn!("the daemon did not stop in time; killing it");
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(unit) = self.unit.take() {
            stop_scope(&unit);
        }
    }
}

/// How a wait for the process ended.
enum Wait {
    Ready,
    Exited(ExitStatus),
    TimedOut,
    Restart,
    /// Every [`Supervisor`] handle is gone.
    Closed,
}

struct Run {
    target: DaemonTarget,
    launch: DaemonLaunch,
    commands: Receiver<Command>,
    states: fmpsc::UnboundedSender<DaemonState>,
    generation: u32,
}

impl Run {
    fn report(&self, state: DaemonState) {
        tracing::info!("daemon supervisor: {state:?}");
        let _ = self.states.unbounded_send(state);
    }

    /// Waits for a command up to `timeout`; `Ok(None)` when none came.
    fn command(&self, timeout: Duration) -> Result<Option<Command>, ()> {
        match self.commands.recv_timeout(timeout) {
            Ok(command) => Ok(Some(command)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err(()),
        }
    }

    fn run(mut self) {
        // Here, off the app's thread: a login shell can take seconds.
        if self.launch.login_path
            && let Some(path) = crate::login_path::login_shell_path()
        {
            self.launch.env.push(("PATH".into(), path));
        }
        let mut attempts = 0;
        loop {
            self.generation += 1;
            self.report(DaemonState::Starting);
            let Outcome {
                reason,
                crash_report,
                reset_budget,
                give_up,
            } = match self.spawn() {
                Err(error) => {
                    let reason = format!("Failed to start the Nerve daemon: {error:#}");
                    let report = write_crash_report(
                        self.target.local_home(),
                        "startupError",
                        &reason,
                        json!({ "error": { "message": format!("{error:#}") } }),
                    );
                    Outcome::new(reason, report)
                }
                Ok(mut process) => match self.supervise(&mut process) {
                    Some(outcome) => outcome,
                    None => return,
                },
            };
            if reset_budget || reason == RESTART_REQUESTED {
                attempts = 0;
            }
            if give_up || attempts >= MAX_RESTART_ATTEMPTS {
                let reason = if give_up {
                    reason
                } else {
                    format!(
                        "Nerve stopped and could not be restarted after {attempts} attempts. {reason}"
                    )
                };
                self.report(DaemonState::Failed {
                    reason,
                    crash_report,
                });
                // Wait for a manual retry.
                loop {
                    match self.command(Duration::from_secs(3600)) {
                        Ok(Some(Command::Restart)) => break,
                        Ok(None) => continue,
                        Err(()) => return,
                    }
                }
                attempts = 0;
                continue;
            }
            attempts += 1;
            self.report(DaemonState::Restarting {
                attempt: attempts,
                reason,
            });
            // A restart request during the backoff skips the rest of it.
            match self.command(restart_backoff(attempts)) {
                Ok(Some(Command::Restart)) => attempts = 0,
                Ok(None) => {}
                Err(()) => return,
            }
        }
    }

    fn spawn(&self) -> Result<Process> {
        let mut spawned = spawn(&self.target, &self.launch, self.generation)?;
        let output = Output::default();
        if let Some(stdout) = spawned.child.stdout.take() {
            output.capture(stdout, "stdout");
        }
        if let Some(stderr) = spawned.child.stderr.take() {
            output.capture(stderr, "stderr");
        }
        Ok(Process {
            stdin: spawned.child.stdin.take(),
            child: spawned.child,
            unit: spawned.systemd_unit,
            output,
            started: Instant::now(),
        })
    }

    /// Runs one process until it exits or is restarted: why, and its crash
    /// report. `None` when the supervisor should end.
    fn supervise(&self, process: &mut Process) -> Option<Outcome> {
        match self.wait_ready(process) {
            Wait::Ready => {}
            Wait::Exited(status) => {
                let reason = format!(
                    "The Nerve daemon exited before it became ready{}.",
                    format_exit(status)
                );
                let output = process.output.tail();
                if is_home_owned_elsewhere(&output) {
                    return self.wait_for_owner();
                }
                let report = self.process_report("startupExit", &reason, process, Some(status));
                // A home that cannot be admitted stays so: no retries.
                if let Some(refusal) = admission_refusal(&output) {
                    let mut outcome = Outcome::new(refusal.to_string(), report);
                    outcome.give_up = true;
                    return Some(outcome);
                }
                return Some(Outcome::new(reason, report));
            }
            Wait::TimedOut => {
                let timeout = readiness_timeout(self.launch.startup_timeout);
                let reason = format!(
                    "The Nerve daemon did not become ready within {}s.",
                    timeout.as_secs()
                );
                process.stop();
                let report = self.process_report("startupTimeout", &reason, process, None);
                return Some(Outcome::new(reason, report));
            }
            Wait::Restart => {
                process.stop();
                return Some(Outcome::new(RESTART_REQUESTED.into(), None));
            }
            Wait::Closed => {
                process.stdin.take();
                return None;
            }
        }
        self.report(DaemonState::Running);
        let ready_at = Instant::now();
        let mut health = HealthTracker::default();
        let mut next_check = Instant::now() + HEALTH_POLL;
        loop {
            if Instant::now() >= next_check {
                if let Some(outcome) = self.check_running(process, &mut health) {
                    return Some(outcome);
                }
                next_check = Instant::now() + HEALTH_POLL;
            }
            if let Some(status) = process.exited() {
                // It was the owner that answered the readiness check.
                if is_home_owned_elsewhere(&process.output.tail()) {
                    return self.wait_for_owner();
                }
                let reason = format!("The Nerve daemon exited{}.", format_exit(status));
                let report = self.process_report("childExit", &reason, process, Some(status));
                let mut outcome = Outcome::new(reason, report);
                outcome.reset_budget = ready_at.elapsed() > HEALTHY_RESET;
                return Some(outcome);
            }
            match self.command(RUNNING_POLL) {
                Ok(None) => {}
                Ok(Some(Command::Restart)) => {
                    process.stop();
                    return Some(Outcome::new(RESTART_REQUESTED.into(), None));
                }
                Err(()) => {
                    process.stdin.take();
                    return None;
                }
            }
        }
    }

    /// Another process owns the home. Adopts its daemon when that answers;
    /// gives up when it does not in time.
    fn wait_for_owner(&self) -> Option<Outcome> {
        tracing::info!(
            "another process owns {}",
            self.target.local_home().display()
        );
        let deadline = Instant::now() + readiness_timeout(self.launch.startup_timeout);
        while Instant::now() < deadline {
            if is_healthy(&self.target).unwrap_or(false) {
                self.report(DaemonState::Adopted);
                return None;
            }
            match self.command(READY_POLL) {
                Ok(None) => {}
                Ok(Some(Command::Restart)) => {
                    return Some(Outcome::new(RESTART_REQUESTED.into(), None));
                }
                Err(()) => return None,
            }
        }
        let mut outcome = Outcome::new(HOME_OWNED_ELSEWHERE.into(), None);
        outcome.give_up = true;
        Some(outcome)
    }

    /// One periodic health check of a running daemon; `Some` when it is
    /// unhealthy and was stopped for a restart.
    fn check_running(&self, process: &mut Process, health: &mut HealthTracker) -> Option<Outcome> {
        if !health.record(check_health(&self.target)) {
            return None;
        }
        // An exit is handled (and reported) by the exit path.
        if process.exited().is_some() {
            return None;
        }
        let last = health.failures.last().cloned()?;
        let status = last.status.map(|s| format!(" {s}")).unwrap_or_default();
        let reason = format!(
            "The Nerve daemon stopped responding after {} failed health checks ({}{status}).",
            health.failures.len(),
            last.outcome
        );
        tracing::warn!("{reason}");
        let diagnostic = request_diagnostic_report(process.child.id(), self.target.local_home());
        let checks: Vec<_> = health.failures.iter().map(HealthCheck::to_json).collect();
        let mut fields = json!({
            "pid": process.child.id(),
            "uptimeMs": process.started.elapsed().as_millis() as u64,
            "outputTail": process.output.tail(),
            "context": { "diagnostic": diagnostic, "checks": checks },
        });
        if let Some(path) = diagnostic.get("path") {
            fields["context"]["diagnosticReport"] = path.clone();
        }
        let report = write_crash_report(self.target.local_home(), "healthFailure", &reason, fields);
        // It may have recovered while the report was captured.
        let recovery = check_health(&self.target);
        if recovery.healthy {
            health.record(recovery);
            return None;
        }
        process.stop();
        Some(Outcome::new(reason, report))
    }

    fn wait_ready(&self, process: &mut Process) -> Wait {
        let deadline = Instant::now() + readiness_timeout(self.launch.startup_timeout);
        loop {
            if let Some(status) = process.exited() {
                return Wait::Exited(status);
            }
            if is_healthy(&self.target).unwrap_or(false) {
                return Wait::Ready;
            }
            if Instant::now() >= deadline {
                return Wait::TimedOut;
            }
            match self.command(READY_POLL) {
                Ok(None) => {}
                Ok(Some(Command::Restart)) => return Wait::Restart,
                Err(()) => return Wait::Closed,
            }
        }
    }

    fn process_report(
        &self,
        kind: &str,
        message: &str,
        process: &Process,
        status: Option<ExitStatus>,
    ) -> Option<PathBuf> {
        let mut fields = json!({
            "pid": process.child.id(),
            "uptimeMs": process.started.elapsed().as_millis() as u64,
            "outputTail": process.output.tail(),
        });
        if let Some(status) = status {
            fields["exitCode"] = json!(status.code());
            fields["signal"] = json!(exit_signal(status));
        }
        write_crash_report(self.target.local_home(), kind, message, fields)
    }
}

const RESTART_REQUESTED: &str = "Restart requested.";
const HOME_OWNED_ELSEWHERE: &str = "Another Nerve process is using this home folder and isn't responding. Quit it or wait for it to finish starting, then try again.";

/// Consecutive failed health checks of a running daemon.
#[derive(Default)]
struct HealthTracker {
    /// The lifecycle the last healthy check reported.
    lifecycle: Option<String>,
    /// The failed checks in a row, the newest last (at most the threshold).
    failures: Vec<HealthCheck>,
}

impl HealthTracker {
    /// Records a check; true when the daemon now counts as unhealthy.
    fn record(&mut self, check: HealthCheck) -> bool {
        if check.healthy {
            self.lifecycle = check.lifecycle;
            self.failures.clear();
            return false;
        }
        // Starting or upgrading storage may be busy rather than hung.
        if matches!(self.lifecycle.as_deref(), Some("starting" | "upgrading")) {
            return false;
        }
        self.failures.push(check);
        if self.failures.len() > UNHEALTHY_THRESHOLD {
            self.failures.remove(0);
        }
        self.failures.len() >= UNHEALTHY_THRESHOLD
    }
}

/// Asks the daemon for a Node diagnostic report (SIGUSR2; the daemon writes
/// `report.*.<pid>.*.json` to `<home>/crashes`) and waits for the file, as
/// the Electron shell does. The outcome and path, for the crash report.
fn request_diagnostic_report(pid: u32, home: &std::path::Path) -> serde_json::Value {
    if !cfg!(unix) {
        return json!({ "outcome": "unsupported" });
    }
    let started = Instant::now();
    let dir = home.join("crashes");
    let names = || -> Vec<String> {
        std::fs::read_dir(&dir)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default()
    };
    let before: std::collections::HashSet<String> = names().into_iter().collect();
    let sent = std::process::Command::new("kill")
        .args(["-USR2", &pid.to_string()])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    let elapsed = || started.elapsed().as_millis() as u64;
    if !sent {
        return json!({
            "outcome": "request_failed",
            "elapsedMs": elapsed(),
            "error": "SIGUSR2 could not be delivered",
        });
    }
    let marker = format!(".{pid}.");
    // (path, size, times seen unchanged)
    let mut candidate: Option<(PathBuf, u64, u32)> = None;
    while started.elapsed() < DIAGNOSTIC_TIMEOUT {
        std::thread::sleep(DIAGNOSTIC_POLL);
        let Some(name) = names().into_iter().find(|n| {
            !before.contains(n)
                && n.starts_with("report.")
                && n.contains(&marker)
                && n.ends_with(".json")
        }) else {
            continue;
        };
        let path = dir.join(name);
        let Ok(size) = std::fs::metadata(&path).map(|m| m.len()) else {
            continue;
        };
        candidate = match candidate {
            Some((p, s, stable)) if p == path && s == size => {
                if stable + 1 >= 2 {
                    return json!({
                        "outcome": "captured",
                        "elapsedMs": elapsed(),
                        "path": path.to_string_lossy(),
                    });
                }
                Some((p, s, stable + 1))
            }
            _ => Some((path, size, 0)),
        };
    }
    json!({ "outcome": "timed_out", "elapsedMs": elapsed() })
}

struct Outcome {
    reason: String,
    crash_report: Option<PathBuf>,
    /// The daemon ran long enough that its crash starts a fresh budget.
    reset_budget: bool,
    /// Restarting would not help; only the user can.
    give_up: bool,
}

impl Outcome {
    fn new(reason: String, crash_report: Option<PathBuf>) -> Self {
        Self {
            reason,
            crash_report,
            reset_budget: false,
            give_up: false,
        }
    }
}

/// ` with code 1`, ` after signal SIGKILL`, or nothing.
pub(crate) fn format_exit(status: ExitStatus) -> String {
    if let Some(signal) = exit_signal(status) {
        return format!(" after signal {signal}");
    }
    status
        .code()
        .map(|code| format!(" with code {code}"))
        .unwrap_or_default()
}

#[cfg(unix)]
fn exit_signal(status: ExitStatus) -> Option<String> {
    use std::os::unix::process::ExitStatusExt;
    let signal = status.signal()?;
    let name = match signal {
        1 => "SIGHUP",
        2 => "SIGINT",
        3 => "SIGQUIT",
        4 => "SIGILL",
        6 => "SIGABRT",
        8 => "SIGFPE",
        9 => "SIGKILL",
        11 => "SIGSEGV",
        13 => "SIGPIPE",
        15 => "SIGTERM",
        _ => return Some(format!("SIG{signal}")),
    };
    Some(name.into())
}

#[cfg(not(unix))]
fn exit_signal(_status: ExitStatus) -> Option<String> {
    None
}

/// Writes a crash report in the contracts' `DaemonCrashReport` shape to
/// `<home>/crashes/<ts>-<id>.json` (mode 0600), as the Electron shell does.
/// `fields` adds the optional properties (pid, exit, output tail, error).
pub(crate) fn write_crash_report(
    home: &std::path::Path,
    kind: &str,
    message: &str,
    fields: serde_json::Value,
) -> Option<PathBuf> {
    let ts = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let id = crate::create_id("crash");
    let mut report = json!({
        "id": id,
        "ts": ts,
        "source": "desktop",
        "kind": kind,
        "message": message,
        "dataDir": home.to_string_lossy(),
        "context": { "client": "nerve-gpui" },
    });
    if let (Some(report), serde_json::Value::Object(mut fields)) = (report.as_object_mut(), fields)
    {
        // `context` adds to the client tag instead of replacing it.
        if let (Some(serde_json::Value::Object(extra)), Some(context)) = (
            fields.remove("context"),
            report.get_mut("context").and_then(|c| c.as_object_mut()),
        ) {
            context.extend(extra);
        }
        report.extend(fields);
    }
    let dir = home.join("crashes");
    let path = dir.join(format!("{}-{id}.json", ts.replace([':', '.'], "-")));
    let written = (|| -> std::io::Result<()> {
        std::fs::create_dir_all(&dir)?;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&path)?;
        file.write_all(format!("{}\n", serde_json::to_string_pretty(&report)?).as_bytes())
    })();
    match written {
        Ok(()) => Some(path),
        Err(e) => {
            tracing::error!("writing a crash report: {e}");
            None
        }
    }
}

#[cfg(test)]
#[path = "tests/supervisor.rs"]
mod tests;
