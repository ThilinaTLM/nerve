//! Starting a local daemon for a Nerve home when none is running, like the
//! Electron shell's owned daemon (`desktop-shell/src/daemon`).
//!
//! A healthy daemon that already serves the home is used as is and never
//! stopped. Otherwise this process starts `workbench-server` and owns it
//! through a [`Supervisor`]: the daemon runs with
//! `NERVE_SHUTDOWN_ON_STDIN_CLOSE=1`, so it shuts down gracefully when its
//! stdin closes, which happens on a restart or when this process exits for
//! any reason.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use futures::channel::mpsc;

use crate::daemon_state::DaemonState;
use crate::discovery::DaemonTarget;
use crate::supervisor::Supervisor;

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
        supervisor: Supervisor,
        /// Every state the supervisor enters, starting with
        /// [`DaemonState::Starting`].
        states: mpsc::UnboundedReceiver<DaemonState>,
    },
}

/// Uses the home's healthy daemon, or starts and supervises one.
pub fn ensure_daemon(target: &DaemonTarget, launch: &DaemonLaunch) -> Result<Daemon> {
    if is_healthy(target)? {
        log::info!(
            "using the running daemon for {}",
            target.local_home().display()
        );
        return Ok(Daemon::Existing);
    }
    if !launch.server_main.exists() {
        bail!(
            "the Nerve workbench server build was not found at {}; run `pnpm --filter @nervekit/workbench-server... build`, or start a daemon and pass --attach",
            launch.server_main.display()
        );
    }
    let (supervisor, states) = Supervisor::start(target.clone(), launch.clone())?;
    Ok(Daemon::Owned { supervisor, states })
}

/// Whether `daemon.json` names a daemon that answers `/api/health` with this
/// home's token. A missing file means no daemon; an unreadable one is an error,
/// so a broken home never gets a second daemon.
pub fn is_healthy(target: &DaemonTarget) -> Result<bool> {
    if !target.local_home().join("daemon.json").exists() {
        return Ok(false);
    }
    let daemon = target.read_daemon_file()?;
    // A copied home keeps the source's daemon.json: that daemon is not ours.
    if !same_dir(Path::new(&daemon.data_dir), target.local_home()) {
        return Ok(false);
    }
    Ok(check_health(target).healthy)
}

/// One `/api/health` check, as the Electron shell records it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HealthCheck {
    pub healthy: bool,
    /// `ok`, `http_error`, `timeout`, `network_error` or `unavailable`
    /// (no `daemon.json`).
    pub outcome: &'static str,
    pub status: Option<u16>,
    pub duration_ms: u64,
    /// The server lifecycle the check reported (`starting`, `upgrading`, …).
    pub lifecycle: Option<String>,
    pub error: Option<String>,
}

impl HealthCheck {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "healthy": self.healthy,
            "outcome": self.outcome,
            "status": self.status,
            "durationMs": self.duration_ms,
            "error": self.error,
        })
    }
}

/// Checks `/api/health` on the port in `daemon.json` with the home's token.
pub(crate) fn check_health(target: &DaemonTarget) -> HealthCheck {
    let started = std::time::Instant::now();
    let unavailable = |error: anyhow::Error| HealthCheck {
        healthy: false,
        outcome: "unavailable",
        status: None,
        duration_ms: 0,
        lifecycle: None,
        error: Some(format!("{error:#}")),
    };
    let daemon = match target.read_daemon_file() {
        Ok(daemon) => daemon,
        Err(e) => return unavailable(e),
    };
    // A daemon that cannot open its home (and so has no token) still answers
    // this machine: it is up, and says what is wrong.
    let token = target.read_token().unwrap_or_default();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(HEALTH_TIMEOUT))
        .http_status_as_error(false)
        .build()
        .into();
    let response = agent
        .get(format!("http://127.0.0.1:{}/api/health", daemon.port))
        .header("authorization", format!("Bearer {token}"))
        .call();
    let duration_ms = started.elapsed().as_millis() as u64;
    match response {
        Ok(mut response) => {
            let status = response.status();
            let lifecycle = status
                .is_success()
                .then(|| response.body_mut().read_to_string().ok())
                .flatten()
                .and_then(|body| serde_json::from_str::<serde_json::Value>(&body).ok())
                .and_then(|body| body.get("lifecycle")?.as_str().map(str::to_string));
            HealthCheck {
                healthy: status.is_success(),
                outcome: if status.is_success() {
                    "ok"
                } else {
                    "http_error"
                },
                status: Some(status.as_u16()),
                duration_ms,
                lifecycle,
                error: None,
            }
        }
        Err(e) => HealthCheck {
            healthy: false,
            outcome: if matches!(e, ureq::Error::Timeout(_)) {
                "timeout"
            } else {
                "network_error"
            },
            status: None,
            duration_ms,
            lifecycle: None,
            error: Some(e.to_string().chars().take(512).collect()),
        },
    }
}

/// A started daemon process, its stdio piped (stdin keeps it alive; output
/// is read by the supervisor), and its systemd scope on Linux.
pub(crate) struct Spawned {
    pub child: Child,
    pub systemd_unit: Option<String>,
}

/// Starts the daemon process. `generation` keeps each restart's systemd
/// scope name unique.
pub(crate) fn spawn(
    target: &DaemonTarget,
    launch: &DaemonLaunch,
    generation: u32,
) -> Result<Spawned> {
    let contained = contained_launch(launch, generation);
    let mut command = Command::new(&contained.program);
    command
        .args(&contained.args)
        .envs(launch.env.iter().map(|(k, v)| (k, v)))
        .env("NERVE_HOME", target.local_home())
        .env(SHUTDOWN_ON_STDIN_CLOSE_ENV, "1")
        .env("NODE_OPTIONS", node_options())
        .env_remove("NERVE_DAEMON_TOKEN")
        // A perf client's trace file is its own: the daemon would pass it on
        // to the clients it launches, which would then write into it too.
        .env_remove("NERVE_GPUI_PERF")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if contained.systemd_unit.is_some() {
        command.env("NERVE_LINUX_DELEGATED_CGROUP", "1");
    }
    let child = command
        .spawn()
        .with_context(|| format!("starting the daemon with {:?}", contained.program))?;
    log::info!(
        "started daemon {} for {} ({})",
        child.id(),
        target.local_home().display(),
        launch.server_main.display()
    );
    Ok(Spawned {
        child,
        systemd_unit: contained.systemd_unit,
    })
}

/// Stops processes the daemon left in its delegated scope.
pub(crate) fn stop_scope(unit: &str) {
    let _ = Command::new("systemctl")
        .args(["--user", "stop", unit])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

struct ContainedLaunch {
    program: OsString,
    args: Vec<OsString>,
    systemd_unit: Option<String>,
}

/// On Linux the daemon runs in its own delegated systemd scope, as under the
/// Electron shell, so it can contain the processes it starts. A daemon started
/// from inside a Nerve-managed process tree keeps that tree's containment.
fn contained_launch(launch: &DaemonLaunch, generation: u32) -> ContainedLaunch {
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
    let unit = format!("nerve-daemon-{}-{generation}.scope", std::process::id());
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
