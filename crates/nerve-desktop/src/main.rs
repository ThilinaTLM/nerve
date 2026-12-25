//! `nerve-gpui`: a native Nerve client. Uses the home's running daemon, or
//! starts one and stops it on exit, like the Electron shell.
//!
//! ```sh
//! nerve-gpui                 # $NERVE_HOME or ~/.nerve
//! nerve-gpui --slot 3        # <repo>/data/storage-3 on the slot's ports (`pnpm gpui:dev --slot 3` also builds and prepares it)
//! nerve-gpui --home <dir>    # any Nerve home
//! nerve-gpui --attach        # only connect; never start a daemon
//! nerve-gpui --theme graphite
//! ```

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use nerve_app::{OwnedDaemon, desktop};
use nerve_client::{
    Daemon, DaemonLaunch, DaemonTarget, checkout_server_main, default_home, ensure_daemon,
};
use nerve_ui::ThemeId;

struct Args {
    home: PathBuf,
    /// `--theme`, which also becomes the stored theme.
    theme: Option<ThemeId>,
    size: (f32, f32),
    /// Only connect to a running daemon.
    attach: bool,
    server_main: Option<PathBuf>,
    /// Environment for a daemon this app starts (a dev slot's ports).
    daemon_env: Vec<(String, String)>,
}

fn parse_args() -> Result<Args> {
    let mut home = None;
    let mut attach = false;
    let mut server_main = None;
    let mut daemon_env = Vec::new();
    let mut theme = None;
    let mut window_size = (1280., 840.);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--home" => home = Some(PathBuf::from(args.next().context("--home needs a path")?)),
            "--slot" => {
                let slot: u32 = args.next().context("--slot needs a number")?.parse()?;
                home = Some(repo_root()?.join("data").join(format!("storage-{slot}")));
                daemon_env = slot_env(slot);
            }
            "--attach" => attach = true,
            "--server" => {
                server_main = Some(PathBuf::from(args.next().context("--server needs a path")?))
            }
            "--theme" => {
                let key = args.next().context("--theme needs a name")?;
                theme = Some(ThemeId::from_key(&key).with_context(|| {
                    let names: Vec<_> = ThemeId::ALL.iter().map(|t| t.key()).collect();
                    format!("unknown theme {key}; one of {}", names.join(", "))
                })?);
            }
            "--size" => {
                let value = args.next().context("--size needs WxH")?;
                let (w, h) = value
                    .split_once('x')
                    .context("--size is WxH, e.g. 1280x800")?;
                window_size = (w.parse()?, h.parse()?);
            }
            "-h" | "--help" => {
                println!(
                    "nerve-gpui [--home <dir> | --slot <n>] [--attach] [--server <main.js>] [--theme <name>] [--size WxH]"
                );
                std::process::exit(0);
            }
            other => bail!("unknown argument {other}"),
        }
    }
    Ok(Args {
        home: home.unwrap_or_else(default_home),
        theme,
        size: window_size,
        attach,
        server_main,
        daemon_env,
    })
}

/// A dev slot's daemon settings, as `scripts/development/storage-slot.ts`
/// assigns them: HTTP on 43967 + 2(n-1), mobile HTTPS on the next port.
fn slot_env(slot: u32) -> Vec<(String, String)> {
    let http = 43967 + 2 * (slot.max(1) - 1);
    [
        ("NERVE_HOST", "127.0.0.1".to_string()),
        ("NERVE_PORT", http.to_string()),
        ("NERVE_HTTPS_PORT", (http + 1).to_string()),
        ("NERVE_ALLOW_REMOTE", "0".to_string()),
        ("NERVE_MOBILE_HTTPS", "1".to_string()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect()
}

/// Uses the home's daemon or starts one; `None` when this app does not own it.
fn start_daemon(args: &Args, target: &DaemonTarget) -> Result<Option<OwnedDaemon>> {
    if args.attach {
        return Ok(None);
    }
    let server_main = match &args.server_main {
        Some(path) => path.clone(),
        None => std::env::current_exe()
            .ok()
            .and_then(|exe| checkout_server_main(&exe))
            .or_else(|| checkout_server_main(&std::env::current_dir().ok()?))
            .context("no Nerve checkout found for the daemon; pass --server <workbench-server main.js> or --attach")?,
    };
    let launch = DaemonLaunch {
        server_main,
        node: std::env::var_os("NERVE_NODE").unwrap_or_else(|| "node".into()),
        env: args.daemon_env.clone(),
    };
    Ok(match ensure_daemon(target, &launch)? {
        Daemon::Existing => None,
        Daemon::Owned { supervisor, states } => Some((supervisor, states)),
    })
}

/// The Nerve checkout (the directory with pnpm-workspace.yaml) above the
/// current directory, for `--slot`.
fn repo_root() -> Result<PathBuf> {
    let cwd = std::env::current_dir()?;
    cwd.ancestors()
        .find(|dir| dir.join("pnpm-workspace.yaml").exists())
        .map(Path::to_path_buf)
        .context("--slot must run inside the Nerve repository")
}

fn main() -> Result<()> {
    nerve_ui::init_text_rendering_env();
    // The SVG parser warns about every unsupported detail of a rendered diagram.
    let log_filter = "warn,usvg=error,simplecss=error";
    let logger =
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(log_filter))
            .build();
    log::set_max_level(logger.filter());
    // Nothing else installs one before `main`.
    let _ = log::set_boxed_logger(Box::new(nerve_app::client_log::Forward(logger)));
    let args = parse_args()?;
    if let Some(result) = desktop::run_preview(args.theme, args.size) {
        return result;
    }
    let daemon = start_daemon(&args, &DaemonTarget::new(args.home.clone()))?;
    let options = desktop::Options {
        home: args.home,
        theme: args.theme,
        size: args.size,
    };
    desktop::run(options, daemon);
    Ok(())
}
