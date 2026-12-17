//! Starting a local daemon for a Nerve home when none is running, like the
//! Electron shell's owned daemon (`desktop-shell/src/daemon`).
//!
//! A healthy daemon that already serves the home is used as is and never
//! stopped. Otherwise this process starts `workbench-server` and owns it: the
//! daemon runs with `NERVE_SHUTDOWN_ON_STDIN_CLOSE=1`, so it shuts down
//! gracefully when its stdin closes, which happens when the [`OwnedDaemon`] is
//! dropped or this process exits for any reason. Readiness is not awaited here:
//! the client keeps reconnecting until `daemon.json` appears.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use futures::channel::oneshot;

use crate::discovery::DaemonTarget;

const HEALTH_TIMEOUT: Duration = Duration::from_millis(1500);
const DEFAULT_MAX_OLD_SPACE_MB: u32 = 4096;
const SHUTDOWN_ON_STDIN_CLOSE_ENV: &str = "NERVE_SHUTDOWN_ON_STDIN_CLOSE";

/// How to start a daemon when the home has none.
#[derive(Clone, Debug)]
pub struct DaemonLaunch {
    /// `packages/workbench-server/dist/main.js` (or a bundled `daemon.js`).
    pub server_main: PathBuf,
    /// The Node.js executable.
    pub node: OsString,
    /// Extra environment for the daemon, e.g. a dev slot's ports.
    pub env: Vec<(String, String)>,
}

/// The outcome of [`ensure_daemon`].
pub enum Daemon {
    /// Another process (a desktop app, `pnpm dev`, the CLI) serves the home.
    Existing,
    Owned {
        daemon: OwnedDaemon,
        /// Resolves with a description of the exit when the daemon process ends.
        exited: oneshot::Receiver<String>,
    },
}

/// A daemon this process started. Dropping it closes the daemon's stdin,
/// which asks it to shut down.
pub struct OwnedDaemon {
    pub pid: u32,
    _stdin: ChildStdin,
}

/// Uses the home's healthy daemon, or starts one.
pub fn ensure_daemon(target: &DaemonTarget, launch: &DaemonLaunch) -> Result<Daemon> {
    if is_healthy(target)? {
        log::info!("using the running daemon for {}", target.home.display());
        return Ok(Daemon::Existing);
    }
    spawn(target, launch)
}

/// Whether `daemon.json` names a daemon that answers `/api/health` with this
/// home's token. A missing file means no daemon; an unreadable one is an error,
/// so a broken home never gets a second daemon.
pub fn is_healthy(target: &DaemonTarget) -> Result<bool> {
    if !target.home.join("daemon.json").exists() {
        return Ok(false);
    }
    let daemon = target.read_daemon_file()?;
    // A copied home keeps the source's daemon.json: that daemon is not ours.
    if !same_dir(Path::new(&daemon.data_dir), &target.home) {
        return Ok(false);
    }
    let token = target.read_token()?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(HEALTH_TIMEOUT))
        .http_status_as_error(false)
        .build()
        .into();
    let healthy = agent
        .get(format!("http://127.0.0.1:{}/api/health", daemon.port))
        .header("authorization", format!("Bearer {token}"))
        .call()
        .is_ok_and(|response| response.status().is_success());
    Ok(healthy)
}

fn spawn(target: &DaemonTarget, launch: &DaemonLaunch) -> Result<Daemon> {
    if !launch.server_main.exists() {
        bail!(
            "the Nerve workbench server build was not found at {}; run `pnpm --filter @nervekit/workbench-server... build`, or start a daemon and pass --attach",
            launch.server_main.display()
        );
    }
    let contained = contained_launch(launch);
    let mut command = Command::new(&contained.program);
    command
        .args(&contained.args)
        .envs(launch.env.iter().map(|(k, v)| (k, v)))
        .env("NERVE_HOME", &target.home)
        .env(SHUTDOWN_ON_STDIN_CLOSE_ENV, "1")
        .env("NODE_OPTIONS", node_options())
        .env_remove("NERVE_DAEMON_TOKEN")
        .stdin(Stdio::piped())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    if contained.systemd_unit.is_some() {
        command.env("NERVE_LINUX_DELEGATED_CGROUP", "1");
    }
    let mut child = command
        .spawn()
        .with_context(|| format!("starting the daemon with {:?}", contained.program))?;
    let pid = child.id();
    log::info!(
        "started daemon {pid} for {} ({})",
        target.home.display(),
        launch.server_main.display()
    );
    let stdin = child.stdin.take().context("daemon stdin")?;
    let (report, exited) = oneshot::channel();
    let unit = contained.systemd_unit;
    std::thread::Builder::new()
        .name("nerve-daemon".into())
        .spawn(move || watch(child, unit, report))
        .context("spawning the daemon watcher")?;
    Ok(Daemon::Owned {
        daemon: OwnedDaemon { pid, _stdin: stdin },
        exited,
    })
}

fn watch(mut child: Child, unit: Option<String>, report: oneshot::Sender<String>) {
    let status = child.wait();
    if let Some(unit) = unit {
        // Stop processes the daemon left in its delegated scope.
        let _ = Command::new("systemctl")
            .args(["--user", "stop", &unit])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let text = match status {
        Ok(status) => format!("the daemon exited ({status})"),
        Err(e) => format!("waiting for the daemon failed: {e}"),
    };
    log::warn!("{text}");
    let _ = report.send(text);
}

struct ContainedLaunch {
    program: OsString,
    args: Vec<OsString>,
    systemd_unit: Option<String>,
}

/// On Linux the daemon runs in its own delegated systemd scope, as under the
/// Electron shell, so it can contain the processes it starts. A daemon started
/// from inside a Nerve-managed process tree keeps that tree's containment.
fn contained_launch(launch: &DaemonLaunch) -> ContainedLaunch {
    let direct: Vec<OsString> = vec![launch.server_main.clone().into_os_string()];
    let env = |key: &str| {
        launch
            .env
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .or_else(|| std::env::var(key).ok())
    };
    let uncontained = env("NERVE_ALLOW_UNCONTAINED_PROCESSES").as_deref() == Some("1")
        || env("NERVE_CGROUP_ROOT").is_some_and(|v| !v.is_empty());
    if !cfg!(target_os = "linux") || uncontained {
        return ContainedLaunch {
            program: launch.node.clone(),
            args: direct,
            systemd_unit: None,
        };
    }
    let unit = format!("nerve-daemon-{}-1.scope", std::process::id());
    let mut args: Vec<OsString> = [
        "--user",
        "--scope",
        "--quiet",
        "--collect",
        &format!("--unit={unit}"),
        "--property=Delegate=yes",
        "--",
    ]
    .iter()
    .map(OsString::from)
    .collect();
    args.push(launch.node.clone());
    args.extend(direct);
    ContainedLaunch {
        program: "systemd-run".into(),
        args,
        systemd_unit: Some(unit),
    }
}

/// The inherited `NODE_OPTIONS` with the daemon heap limit
/// (`NERVE_DAEMON_MAX_OLD_SPACE_MB`, default 4096 MB) replacing any other.
fn node_options() -> String {
    let heap = std::env::var("NERVE_DAEMON_MAX_OLD_SPACE_MB")
        .ok()
        .and_then(|v| v.trim().parse::<u32>().ok())
        .filter(|mb| *mb > 0)
        .unwrap_or(DEFAULT_MAX_OLD_SPACE_MB);
    let inherited = std::env::var("NODE_OPTIONS").unwrap_or_default();
    inherited
        .split_whitespace()
        .filter(|o| {
            !o.starts_with("--max-old-space-size") && !o.starts_with("--max_old_space_size")
        })
        .map(str::to_string)
        .chain([format!("--max-old-space-size={heap}")])
        .collect::<Vec<_>>()
        .join(" ")
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// `packages/workbench-server/dist/main.js` in the Nerve checkout that
/// contains `start` (the executable or the working directory).
pub fn checkout_server_main(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|dir| dir.join("pnpm-workspace.yaml").exists())
        .map(|repo| repo.join("packages/workbench-server/dist/main.js"))
}
