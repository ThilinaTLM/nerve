//! Command line: the desktop app's flags, the listener flags passed to the
//! daemon this app starts, and folders to open.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use nerve_client::default_home;
use nerve_ui::ThemeId;

pub const USAGE: &str = "nerve-gpui [folder…] [--local] [--home <dir> | --slot <n>] [--attach] \
[--connect <url> [--pair-code <code>]] \
[--server <binary>] [--host <host>] [--port <n>] [--https-port <n>] [--allow-remote] \
[--mobile-https] [--theme <name>] [--size WxH] [--version]";

#[derive(Debug)]
pub struct Args {
    pub home: PathBuf,
    /// `--theme`, which also becomes the stored theme.
    pub theme: Option<ThemeId>,
    pub size: (f32, f32),
    /// Only connect to a running daemon.
    pub attach: bool,
    pub server: Option<PathBuf>,
    /// `--connect`: the daemon on another machine to use instead.
    pub connect: Option<String>,
    /// The one-time code that pairs this desktop with it.
    pub pair_code: Option<String>,
    /// Listener flags for a daemon this app starts.
    pub daemon_args: Vec<String>,
    /// Environment for a daemon this app starts (a dev slot's ports).
    pub daemon_env: Vec<(String, String)>,
    pub folders: Vec<PathBuf>,
}

/// What the command line asks for.
#[derive(Debug)]
pub enum Command {
    Run(Box<Args>),
    Help,
    Version,
}

/// `args` excludes the executable; relative paths are taken from `cwd`.
pub fn parse(args: impl IntoIterator<Item = String>, cwd: &Path) -> Result<Command> {
    let mut parsed = Args {
        home: PathBuf::new(),
        theme: None,
        size: (1280., 840.),
        attach: false,
        server: None,
        connect: None,
        pair_code: None,
        daemon_args: Vec::new(),
        daemon_env: Vec::new(),
        folders: Vec::new(),
    };
    let mut home = None;
    let mut local = false;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value.to_string())),
            _ => (arg.as_str(), None),
        };
        let mut value = || {
            inline
                .clone()
                .or_else(|| args.next())
                .filter(|v| !v.is_empty())
                .with_context(|| format!("Missing value for {flag}."))
        };
        match flag {
            "" | "--" => {}
            "--local" => local = true,
            "--connect" => parsed.connect = Some(value()?),
            "--pair-code" => parsed.pair_code = Some(value()?),
            "--allow-remote" | "--mobile-https" => parsed.daemon_args.push(flag.to_string()),
            "--host" => parsed.daemon_args.extend([flag.to_string(), value()?]),
            "--port" | "--https-port" => {
                let port = value()?;
                if !port.parse::<u16>().is_ok_and(|p| p > 0) {
                    bail!("Invalid port: {port}");
                }
                parsed.daemon_args.extend([flag.to_string(), port]);
            }
            "--home" => home = Some(PathBuf::from(value()?)),
            "--slot" => {
                let slot: u32 = value()?.parse().context("--slot needs a number")?;
                home = Some(repo_root(cwd)?.join(format!("local/slots/{slot}/home")));
                parsed.daemon_env = slot_env(slot);
            }
            "--attach" => parsed.attach = true,
            "--server" => parsed.server = Some(cwd.join(value()?)),
            "--theme" => {
                let key = value()?;
                parsed.theme = Some(ThemeId::from_key(&key).with_context(|| {
                    let names: Vec<_> = ThemeId::ALL.iter().map(|t| t.key()).collect();
                    format!("unknown theme {key}; one of {}", names.join(", "))
                })?);
            }
            "--size" => {
                let value = value()?;
                let (w, h) = value
                    .split_once('x')
                    .context("--size is WxH, e.g. 1280x800")?;
                parsed.size = (w.parse()?, h.parse()?);
            }
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            _ if arg.starts_with('-') => bail!("unknown argument {arg}"),
            _ => {
                // Anything else is a folder to open; what is not one is ignored.
                let path = cwd.join(&arg);
                if path.is_dir() {
                    // Not the `\\?\` form on Windows: the server stores the path as given.
                    parsed
                        .folders
                        .push(nerve_compat::path::realpath(&path).unwrap_or(path));
                }
            }
        }
    }
    if local && parsed.connect.is_some() {
        bail!("Use either --local or --connect, not both.");
    }
    parsed.home = home.unwrap_or_else(default_home);
    Ok(Command::Run(Box::new(parsed)))
}

/// A dev slot's daemon settings, the slot rule of `xtask`: HTTP on 43967 + 2(n-1), mobile HTTPS on the next port.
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

/// The Nerve checkout (the directory with pnpm-workspace.yaml) above `cwd`,
/// for `--slot`.
fn repo_root(cwd: &Path) -> Result<PathBuf> {
    cwd.ancestors()
        .find(|dir| dir.join("pnpm-workspace.yaml").exists())
        .map(Path::to_path_buf)
        .context("--slot must run inside the Nerve repository")
}

#[cfg(test)]
#[path = "tests/args.rs"]
mod tests;
