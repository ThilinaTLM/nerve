//! The command line of `nerve-server web` and what it prints. Every command a
//! user is told to type is the `npx` one at this version.

use anyhow::{anyhow, bail};
use serde_json::Value;

use crate::lifecycle::VERSION;

const DEFAULT_PORT: u64 = 3750;
const DEFAULT_TTL: u64 = 120;

pub fn usage() -> String {
    format!(
        "Usage:
  npx @nervekit/web@{VERSION} [options]        Run the Nerve server and the web client
  npx @nervekit/web@{VERSION} pair [options]   Print a pairing code for the server on this machine

Options:
  --tailscale       Let your other devices in, over Tailscale
  --no-daemon       Serve only the web client, without a Nerve server
  --port <port>     Port of the web client on this machine (default 3750)
  --home <dir>      Nerve home (default: $NERVE_HOME or ~/.nerve)
  --ttl <seconds>   With pair: how long the code works, 30 to 300 (default 120)

A Nerve server that already runs for the home is used as it is. Otherwise one is
started, and stopped again with this command.
"
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Serve,
    Pair,
    Help,
    Version,
}

#[derive(Debug, PartialEq, Eq)]
pub struct WebOptions {
    pub command: Command,
    pub daemon: bool,
    pub tailscale: bool,
    pub port: u16,
    pub ttl_seconds: u64,
    pub home: Option<String>,
    /// A client build on disk instead of the embedded one (development).
    pub dist: Option<String>,
    /// The `nerve-web-serve` the launcher found.
    pub web_serve: Option<String>,
}

fn integer(name: &str, text: &str, min: u64, max: u64) -> anyhow::Result<u64> {
    text.trim()
        .parse::<u64>()
        .ok()
        .filter(|value| (min..=max).contains(value))
        .ok_or_else(|| anyhow!("{name} needs a number from {min} to {max}."))
}

pub fn parse(args: &[String]) -> anyhow::Result<WebOptions> {
    let mut options = WebOptions {
        command: Command::Serve,
        daemon: true,
        tailscale: false,
        port: DEFAULT_PORT as u16,
        ttl_seconds: DEFAULT_TTL,
        home: None,
        dist: None,
        web_serve: None,
    };
    let (mut port, mut ttl) = (None, None);
    let (mut help, mut version) = (false, false);
    let mut positionals: Vec<&str> = Vec::new();
    let mut rest = args.iter().filter(|arg| *arg != "--");
    while let Some(arg) = rest.next() {
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value)),
            _ => (arg.as_str(), None),
        };
        let flag = match name {
            "--tailscale" => Some(&mut options.tailscale),
            "--help" | "-h" => Some(&mut help),
            "--version" | "-v" => Some(&mut version),
            _ => None,
        };
        if let Some(flag) = flag {
            if inline.is_some() {
                bail!("Option '{name}' does not take an argument");
            }
            *flag = true;
            continue;
        }
        if name == "--no-daemon" {
            if inline.is_some() {
                bail!("Option '{name}' does not take an argument");
            }
            options.daemon = false;
            continue;
        }
        let value = match name {
            "--port" => &mut port,
            "--ttl" => &mut ttl,
            "--home" => &mut options.home,
            "--dist" => &mut options.dist,
            "--web-serve" => &mut options.web_serve,
            _ if name.starts_with('-') && name.len() > 1 => bail!(
                "Unknown option '{name}'. To specify a positional argument starting with a '-', \
                 place it at the end of the command after '--', as in '-- \"{name}\"'"
            ),
            _ => {
                positionals.push(arg);
                continue;
            }
        };
        let text = inline.map(str::to_owned).or_else(|| {
            rest.next()
                .filter(|value| !value.starts_with('-'))
                .cloned()
        });
        *value = Some(text.ok_or_else(|| anyhow!("Option '{name} <value>' argument missing"))?);
    }
    let pair = positionals.first() == Some(&"pair");
    if positionals.len() > usize::from(pair) {
        bail!("Unknown command: {}", positionals.join(" "));
    }
    options.command = if help {
        Command::Help
    } else if version {
        Command::Version
    } else if pair {
        Command::Pair
    } else {
        Command::Serve
    };
    if let Some(port) = port {
        options.port = integer("--port", &port, 1, 65_535)? as u16;
    }
    if let Some(ttl) = ttl {
        options.ttl_seconds = integer("--ttl", &ttl, 30, 300)?;
    }
    Ok(options)
}

/// The page's Tailscale port: one the server does not use itself.
pub fn page_tailscale_port(server: Option<&str>) -> u16 {
    let used = server
        .and_then(|url| url::Url::parse(url).ok())
        .and_then(|url| url.port_or_known_default());
    if used == Some(8443) { 10_000 } else { 8443 }
}

/// Whether the page can resolve this startup failure, so it is worth opening.
pub fn recoverable_in_browser(failure: &Value) -> bool {
    failure["retryable"] == true || failure["rollbackAvailable"] == true
}

/// A link that fills in the page's form.
pub fn connect_link(page: &str, server: &str, code: &str) -> String {
    format!("{page}/#server={server}&pair={code}")
}

/// What to do about a tunnel problem (`TunnelProblem` on the wire), for a
/// terminal.
pub fn tunnel_problem_text(problem: &Value) -> String {
    let port = &problem["httpsPort"];
    let dns = "https://login.tailscale.com/admin/dns";
    match problem["code"].as_str().unwrap_or_default() {
        "not_installed" => "Tailscale is not installed: https://tailscale.com/download".into(),
        "not_running" => "Tailscale is not running. Start it and sign in: sudo tailscale up".into(),
        "no_magic_dns" => format!("Turn on MagicDNS for your tailnet: {dns}"),
        "serve_not_enabled" => format!(
            "Turn on Tailscale Serve and HTTPS for your tailnet: {}",
            problem["approvalUrl"].as_str().unwrap_or(dns)
        ),
        "permission_denied" => {
            "Tailscale needs a one-time permission: sudo tailscale set --operator=$USER".into()
        }
        "port_in_use" => format!(
            "Another service uses port {port} on Tailscale. Choose another port for Nerve in Settings → Remote access."
        ),
        "funnel_enabled" => format!(
            "Tailscale Funnel exposes Nerve to the internet. Turn it off: tailscale funnel --https={port} off"
        ),
        "entry_changed" => "The Tailscale Serve setup changed while Nerve was using it.".into(),
        _ => format!(
            "Tailscale returned an error: {}",
            problem["detail"].as_str().unwrap_or_default()
        ),
    }
}

#[cfg(test)]
#[path = "tests/web_options.rs"]
mod tests;
