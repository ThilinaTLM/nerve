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

use crate::version::{VERSION, accepts_version};
use crate::daemon_state::DaemonState;
use crate::discovery::{DaemonFile, DaemonTarget};
use crate::supervisor::Supervisor;

const HEALTH_TIMEOUT: Duration = Duration::from_millis(1500);
const DEFAULT_MAX_OLD_SPACE_MB: u32 = 4096;
const SHUTDOWN_ON_STDIN_CLOSE_ENV: &str = "NERVE_SHUTDOWN_ON_STDIN_CLOSE";

/// How to start a daemon when the home has none.
#[derive(Clone, Debug)]
pub struct DaemonLaunch {
    /// The server binary, or a `.js` entry of the Node server.
    pub server: PathBuf,
    /// The Node.js executable that runs a `.js` entry. A server binary gets
    /// `NERVE_NODE` from the environment.
    pub node: OsString,
    /// Listener flags (`--host`, `--port`, `--allow-remote`, …).
    pub args: Vec<String>,
    /// Extra environment for the daemon, e.g. a dev slot's ports.
    pub env: Vec<(String, String)>,
    /// How long it may take to answer (the home's `startupTimeoutMs`);
    /// `NERVE_DAEMON_STARTUP_TIMEOUT_MS` wins over it.
    pub startup_timeout: Option<Duration>,
    /// Ask the login shell for `PATH` first (macOS).
    pub login_path: bool,
}

impl DaemonLaunch {
    fn runs_with_node(&self) -> bool {
        self.server
            .extension()
            .is_some_and(|e| e == "js" || e == "mjs" || e == "cjs")
    }

    fn setting(&self, key: &str) -> Option<String> {
        self.env
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .or_else(|| std::env::var(key).ok())
    }

    fn flag(&self, name: &str) -> Option<&str> {
        let at = self.args.iter().position(|a| a == name)?;
        self.args.get(at + 1).map(String::as_str)
    }

    /// Whether other computers are to reach the daemon.
    fn wants_lan(&self) -> bool {
        let host = self
            .flag("--host")
            .map(str::to_string)
            .or_else(|| self.setting("NERVE_HOST"));
        self.args.iter().any(|a| a == "--allow-remote")
            || self.setting("NERVE_ALLOW_REMOTE").as_deref() == Some("1")
            || host.is_some_and(|host| !host.is_empty() && !is_loopback_host(&host))
    }
}

fn is_loopback_host(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// Why a daemon that already runs cannot serve this launch.
fn check_existing(daemon: &DaemonFile, launch: &DaemonLaunch) -> Result<()> {
    if !accepts_version(&daemon.version) {
        bail!(
            "A Nerve daemon from version {} is already running for this home, but this app is \
             version {VERSION}. Quit the other Nerve first, then try again.",
            daemon.version
        );
    }
    let url = format!("http://{}:{}", daemon.host, daemon.port);
    if launch.wants_lan() && is_loopback_host(&daemon.host) {
        bail!(
            "A Nerve daemon is already running at {url}, but it is bound to {} and cannot accept \
             LAN clients. Stop the existing daemon through its owner, then restart your desktop \
             with LAN access enabled.",
            daemon.host
        );
    }
    if launch.args.iter().any(|a| a == "--mobile-https") && daemon.mobile_https.is_none() {
        bail!(
            "A Nerve daemon is already running at {url}, but mobile HTTPS is not enabled. Stop \
             the existing daemon, then run with --mobile-https again."
        );
    }
    Ok(())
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
        check_existing(&target.read_daemon_file()?, launch)?;
        log::info!(
            "using the running daemon for {}",
            target.local_home().display()
        );
        return Ok(Daemon::Existing);
    }
    if !launch.server.exists() {
        bail!(
            "the Nerve server was not found at {}; build it, or start a daemon and pass --attach",
            launch.server.display()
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
        .env_remove("NERVE_DAEMON_TOKEN")
        // A perf client's trace file is its own: the daemon would pass it on
        // to the clients it launches, which would then write into it too.
        .env_remove("NERVE_GPUI_PERF")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if launch.runs_with_node() {
        command.env("NODE_OPTIONS", node_options());
    }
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
        launch.server.display()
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
    let (program, direct): (OsString, Vec<OsString>) = if launch.runs_with_node() {
        let script = std::iter::once(launch.server.clone().into_os_string());
        let args = launch.args.iter().map(OsString::from);
        (launch.node.clone(), script.chain(args).collect())
    } else {
        let args = launch.args.iter().map(OsString::from).collect();
        (launch.server.clone().into_os_string(), args)
    };
    let env = |key: &str| launch.setting(key);
    let uncontained = env("NERVE_ALLOW_UNCONTAINED_PROCESSES").as_deref() == Some("1")
        || env("NERVE_CGROUP_ROOT").is_some_and(|v| !v.is_empty());
    if !cfg!(target_os = "linux") || uncontained {
        return ContainedLaunch {
            program,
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
    args.push(program);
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

#[cfg(test)]
#[path = "tests/daemon.rs"]
mod tests;
