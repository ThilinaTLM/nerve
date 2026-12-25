//! `nerve-gpui`: a native Nerve client. Uses the home's running daemon, or
//! starts one and stops it on exit, like the Electron shell.
//!
//! ```sh
//! nerve-gpui                 # $NERVE_HOME or ~/.nerve
//! nerve-gpui --slot 3        # <repo>/data/storage-3 on the slot's ports (`pnpm gpui:dev --slot 3` also builds and prepares it)
//! nerve-gpui --home <dir>    # any Nerve home
//! nerve-gpui --attach        # only connect; never start a daemon
//! nerve-gpui --connect <url> [--pair-code <code>]  # a daemon on another machine
//! nerve-gpui <folder>        # offer to open it, in the window already there
//! nerve-gpui --theme graphite
//! ```

mod args;
mod instance;
mod keychain;
mod logs;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context as _, Result};
use nerve_app::{OwnedDaemon, desktop};
use nerve_client::{
    Daemon, DaemonLaunch, DaemonTarget, checkout_server_main, connect_remote, ensure_daemon,
    normalize_remote_url,
};

use crate::args::{Args, Command};
use crate::instance::Claim;

/// The server to start when `--server` names none: the binary beside this
/// one, else the checkout's Node server.
fn default_server() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok();
    let beside = exe
        .as_ref()
        .map(|exe| exe.with_file_name(format!("nerve-server{}", std::env::consts::EXE_SUFFIX)));
    beside
        .filter(|path| path.is_file())
        .or_else(|| exe.and_then(|exe| checkout_server_main(&exe)))
        .or_else(|| checkout_server_main(&std::env::current_dir().ok()?))
}

/// The settings of the home's `config/daemon.json` that the launch needs.
fn startup_timeout(home: &Path) -> Option<std::time::Duration> {
    let bytes = std::fs::read(home.join("config").join("daemon.json")).ok()?;
    let config: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let ms = config["process"]["startupTimeoutMs"].as_u64()?;
    (ms > 0).then(|| std::time::Duration::from_millis(ms))
}

/// Uses the home's daemon or starts one; `None` when this app does not own it.
fn start_daemon(args: &Args, target: &DaemonTarget) -> Result<Option<OwnedDaemon>> {
    if args.attach {
        return Ok(None);
    }
    let server = args.server.clone().or_else(default_server).context(
        "no Nerve server found; pass --server <nerve-server> or --attach to use a running one",
    )?;
    let launch = DaemonLaunch {
        server,
        node: std::env::var_os("NERVE_NODE").unwrap_or_else(|| "node".into()),
        args: args.daemon_args.clone(),
        env: args.daemon_env.clone(),
        startup_timeout: startup_timeout(&args.home),
        login_path: true,
    };
    Ok(match ensure_daemon(target, &launch)? {
        Daemon::Existing => None,
        Daemon::Owned { supervisor, states } => Some((supervisor, states)),
    })
}

/// What the device is called in the daemon's list of paired devices.
fn device_name() -> String {
    let host = std::process::Command::new("hostname")
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty());
    match host {
        Some(host) => format!("Nerve Desktop ({host})"),
        None => "Nerve Desktop".into(),
    }
}

/// Where the client keeps its own state for a remote daemon, which has no
/// home on this machine.
fn remote_storage(origin: &str) -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("nerve-gpui")
        .join("servers")
        .join(format!("{:016x}", instance::fnv1a(origin.as_bytes())))
}

fn main() -> Result<()> {
    nerve_ui::init_text_rendering_env();
    // The SVG parser warns about every unsupported detail of a rendered diagram.
    let log_filter = "warn,usvg=error,simplecss=error";
    let logger =
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(log_filter))
            .build();
    // The desktop log keeps some `info` records the console does not show.
    log::set_max_level(logger.filter().max(log::LevelFilter::Info));
    // Nothing else installs one before `main`.
    let _ = log::set_boxed_logger(Box::new(nerve_app::client_log::Forward(logs::Desktop(
        logger,
    ))));
    let cwd = std::env::current_dir()?;
    let args = match args::parse(std::env::args().skip(1), &cwd)? {
        Command::Run(args) => args,
        Command::Help => {
            println!("{}", args::USAGE);
            return Ok(());
        }
        Command::Version => {
            println!("nerve-gpui {}", nerve_client::VERSION);
            return Ok(());
        }
    };
    if let Some(result) = desktop::run_preview(args.theme, args.size) {
        return result;
    }
    let profile = std::env::var("NERVE_GPUI_STORAGE").unwrap_or_default();
    // Without a claim (no writable runtime directory) the app still opens.
    let origin = args
        .connect
        .as_deref()
        .map(normalize_remote_url)
        .transpose()?;
    // One window per home, or per remote daemon.
    let owner = origin.as_ref().map_or(args.home.as_path(), Path::new);
    let claim = instance::claim(owner, &profile, &args.folders)
        .inspect_err(|e| log::warn!("single instance: {e:#}"));
    let (_instance, requests) = match claim {
        Ok(Claim::Handed) => return Ok(()),
        Ok(Claim::First {
            instance,
            sender,
            requests,
        }) => (Some(instance), Some((sender, requests))),
        Err(e) if e.to_string().starts_with("Nerve is already running") => return Err(e),
        Err(_) => (None, None),
    };
    let (sender, requests) = requests.unwrap_or_else(futures::channel::mpsc::unbounded);
    logs::open(&args.home);
    if !args.folders.is_empty() {
        let _ = sender.unbounded_send(args.folders.clone());
    }
    let mut options = desktop::Options {
        remote: None,
        home: args.home.clone(),
        theme: args.theme,
        size: args.size,
        open: sender,
        requests,
    };
    let started = match &origin {
        Some(origin) => {
            log::info!("Connecting to remote daemon {origin}");
            connect_remote(
                origin,
                args.pair_code.as_deref(),
                &device_name(),
                Arc::new(keychain::Keychain::default()),
            )
            .map(|target| {
                options.remote = Some(desktop::Remote {
                    target,
                    storage: remote_storage(origin),
                });
                None
            })
        }
        None => {
            log::info!("Ensuring local daemon");
            start_daemon(&args, &DaemonTarget::new(args.home.clone()))
        }
    };
    match started {
        Ok(daemon) => desktop::run(options, daemon),
        Err(e) => {
            log::error!("Failed during app startup: {e:#}");
            desktop::run_startup_failure(options, format!("{e:#}"));
        }
    }
    Ok(())
}
