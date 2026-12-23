//! Publishes the page to the user's tailnet, over HTTPS, for as long as this
//! program runs.

use std::net::SocketAddr;

use anyhow::{Context as _, Result, bail};
use tokio::process::Command;

/// 443 is what the Nerve server itself uses by default.
pub const DEFAULT_PORT: u16 = 8443;

#[cfg(target_os = "macos")]
const BUNDLED: Option<&str> = Some("/Applications/Tailscale.app/Contents/MacOS/Tailscale");
#[cfg(windows)]
const BUNDLED: Option<&str> = Some(r"C:\Program Files\Tailscale\tailscale.exe");
#[cfg(not(any(target_os = "macos", windows)))]
const BUNDLED: Option<&str> = None;

/// Runs `tailscale serve` in the foreground: it prints the address (or what
/// the user must allow first), and removes its entry when it stops. Returns
/// when this program is asked to stop, or with an error if Tailscale gives up.
pub async fn publish(page: SocketAddr, port: u16) -> Result<()> {
    let spawn = |program: &str| {
        Command::new(program)
            .args(["serve", "--yes", &format!("--https={port}")])
            .arg(format!("http://{page}"))
            .kill_on_drop(true)
            .spawn()
    };
    let mut serve = spawn("tailscale")
        .or_else(|error| BUNDLED.map_or(Err(error), spawn))
        .context("running `tailscale`; is it installed?")?;
    tokio::select! {
        status = serve.wait() => bail!("`tailscale serve` stopped ({})", status?),
        // Dropping `serve` stops it.
        result = stop_requested() => result,
    }
}

#[cfg(unix)]
async fn stop_requested() -> Result<()> {
    use tokio::signal::unix::{SignalKind, signal};
    let mut terminate = signal(SignalKind::terminate())?;
    tokio::select! {
        result = tokio::signal::ctrl_c() => Ok(result?),
        _ = terminate.recv() => Ok(()),
    }
}

#[cfg(not(unix))]
async fn stop_requested() -> Result<()> {
    Ok(tokio::signal::ctrl_c().await?)
}
