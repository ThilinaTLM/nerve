//! The Tailscale CLI, for the private tunnel. Reading its output is pure; [`Cli`]
//! only runs the binary. Nerve never runs `sudo`: a missing permission becomes a
//! problem the user fixes once.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use async_trait::async_trait;
use nerve_contracts::RemoteAccessProblem;
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio::sync::mpsc;

const TIMEOUT: Duration = Duration::from_secs(20);
const APPROVAL: &str = "https://login.tailscale.com/f/serve?";

/// Where the app bundle keeps the CLI when it is not on `PATH`.
fn bundled() -> Option<&'static str> {
    if cfg!(target_os = "macos") {
        Some("/Applications/Tailscale.app/Contents/MacOS/Tailscale")
    } else if cfg!(windows) {
        Some("C:\\Program Files\\Tailscale\\tailscale.exe")
    } else {
        None
    }
}

fn executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .is_ok_and(|found| found.is_file() && found.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    path.is_file()
}

pub fn locate(path: Option<std::ffi::OsString>) -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "tailscale.exe"
    } else {
        "tailscale"
    };
    let on_path = path.as_deref().map(std::env::split_paths);
    on_path
        .into_iter()
        .flatten()
        .filter(|directory| !directory.as_os_str().is_empty())
        .map(|directory| directory.join(name))
        .chain(bundled().map(PathBuf::from))
        .find(|candidate| executable(candidate))
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Node {
    pub running: bool,
    /// The MagicDNS name without the trailing dot.
    pub dns_name: Option<String>,
    /// Names Tailscale can issue certificates for; empty until HTTPS is enabled.
    pub cert_domains: Vec<String>,
}

pub fn parse_status(status: &Value) -> Node {
    let dns_name = status["Self"]["DNSName"]
        .as_str()
        .filter(|name| !name.is_empty())
        .map(|name| name.strip_suffix('.').unwrap_or(name).to_lowercase());
    let cert_domains = status["CertDomains"].as_array();
    Node {
        running: status["BackendState"] == "Running",
        dns_name,
        cert_domains: cert_domains
            .into_iter()
            .flatten()
            .filter_map(|domain| Some(domain.as_str()?.to_lowercase()))
            .collect(),
    }
}

/// The node's host name, or what blocks the tunnel before anything is changed.
pub fn node_host(node: &Node) -> Result<String, RemoteAccessProblem> {
    if !node.running {
        return Err(RemoteAccessProblem::NotRunning);
    }
    let Some(name) = node.dns_name.clone() else {
        return Err(RemoteAccessProblem::NoMagicDns);
    };
    if !node.cert_domains.contains(&name) {
        return Err(RemoteAccessProblem::ServeNotEnabled { approval_url: None });
    }
    Ok(name)
}

/// The approval link `tailscale serve` prints, and waits on, when Serve is off.
pub fn approval_url(output: &str) -> Option<String> {
    let start = output.find(APPROVAL)?;
    let url: String = output[start..]
        .chars()
        .take_while(|c| !c.is_whitespace())
        .collect();
    (url.len() > APPROVAL.len()).then_some(url)
}

fn permission_denied(output: &str) -> bool {
    let output = output.to_lowercase();
    [
        "access denied",
        "permission denied",
        "must be root",
        "use 'sudo",
    ]
    .iter()
    .any(|phrase| output.contains(phrase))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServeEntry {
    /// Nothing is served on this HTTPS port.
    Absent,
    /// This port proxies to our listener.
    Ours { funnel: bool },
    /// It proxies to the port we listened on before a restart moved us.
    Stale,
    /// Something else owns this port; it is never overwritten.
    Other,
}

fn proxy(handler: &Value) -> &str {
    let value = handler["Proxy"].as_str().unwrap_or_default();
    value.strip_suffix('/').unwrap_or(value)
}

/// Reads `tailscale serve status --json` (1.104) for one HTTPS port.
pub fn serve_entry(
    status: &Value,
    host: &str,
    https_port: u64,
    target: &str,
    previous_target: Option<&str>,
) -> ServeEntry {
    let key = format!("{host}:{https_port}");
    let web = &status["Web"][&key];
    if status["TCP"][https_port.to_string()].is_null() && web.is_null() {
        return ServeEntry::Absent;
    }
    let found = web["Handlers"]
        .as_object()
        .filter(|handlers| handlers.len() == 1)
        .and_then(|handlers| handlers.get("/"))
        .map(proxy)
        .filter(|found| !found.is_empty());
    match found {
        Some(found) if found == target => ServeEntry::Ours {
            funnel: status["AllowFunnel"][&key] == true,
        },
        Some(found) if Some(found) == previous_target => ServeEntry::Stale,
        _ => ServeEntry::Other,
    }
}

/// Whether any entry that proxies to `target` is open to the internet.
pub fn funnel_exposes(status: &Value, target: &str) -> bool {
    let web = status["Web"].as_object();
    web.into_iter().flatten().any(|(key, web)| {
        let handlers = web["Handlers"].as_object();
        status["AllowFunnel"][key] == true
            && handlers
                .into_iter()
                .flatten()
                .any(|(_, handler)| proxy(handler) == target)
    })
}

#[async_trait]
pub trait Tailscale: Send + Sync {
    /// The message of a failed command, when it fails.
    async fn status(&self) -> Result<Node, String>;
    async fn serve_status(&self) -> Result<Value, String>;
    /// Adds `https:<https_port>` to `target` in the background.
    async fn serve(&self, https_port: u64, target: &str) -> Result<(), RemoteAccessProblem>;
    /// Removes what serves `https_port`; callers check that it is ours first.
    async fn serve_off(&self, https_port: u64) -> Result<(), RemoteAccessProblem>;
}

struct Ran {
    /// `None` for a timeout or an early stop.
    code: Option<i32>,
    output: String,
    timed_out: bool,
}

pub struct Cli(pub PathBuf);

fn forward(stream: Option<impl AsyncRead + Unpin + Send + 'static>, to: mpsc::Sender<Vec<u8>>) {
    let Some(mut stream) = stream else { return };
    tokio::spawn(async move {
        let mut chunk = vec![0; 4096];
        while let Ok(read @ 1..) = stream.read(&mut chunk).await {
            if to.send(chunk[..read].to_vec()).await.is_err() {
                return;
            }
        }
    });
}

impl Cli {
    /// Runs the CLI, and stops early once the output carries an approval link.
    async fn run(&self, args: &[&str], stop_on_approval: bool) -> Ran {
        let mut command = Command::new(&self.0);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                return Ran {
                    code: Some(-1),
                    output: error.to_string(),
                    timed_out: false,
                };
            }
        };
        let (sender, mut chunks) = mpsc::channel(16);
        forward(child.stdout.take(), sender.clone());
        forward(child.stderr.take(), sender);
        let mut output = Vec::new();
        let finished = tokio::time::timeout(TIMEOUT, async {
            while let Some(chunk) = chunks.recv().await {
                output.extend(chunk);
                if stop_on_approval && approval_url(&String::from_utf8_lossy(&output)).is_some() {
                    return None;
                }
            }
            let status = child.wait().await.ok()?;
            status.code()
        })
        .await;
        Ran {
            code: finished.as_ref().ok().copied().flatten(),
            timed_out: finished.is_err(),
            output: String::from_utf8_lossy(&output).into_owned(),
        }
    }

    async fn json(&self, args: &[&str]) -> Result<Value, String> {
        let ran = self.run(args, false).await;
        if ran.code != Some(0) {
            let output = ran.output.trim();
            return Err(match output.is_empty() {
                true => format!("tailscale {}", args.join(" ")),
                false => output.to_owned(),
            });
        }
        serde_json::from_str(&ran.output).map_err(|error| error.to_string())
    }
}

fn outcome(ran: Ran) -> Result<(), RemoteAccessProblem> {
    if let Some(url) = approval_url(&ran.output) {
        return Err(RemoteAccessProblem::ServeNotEnabled {
            approval_url: Some(url),
        });
    }
    if permission_denied(&ran.output) {
        return Err(RemoteAccessProblem::PermissionDenied);
    }
    if ran.code == Some(0) {
        return Ok(());
    }
    let last = ran.output.trim().lines().last().filter(|l| !l.is_empty());
    let detail = match ran.timed_out {
        true => "tailscale did not respond",
        false => last.unwrap_or("tailscale failed"),
    };
    Err(RemoteAccessProblem::CommandFailed {
        detail: detail.to_owned(),
    })
}

#[async_trait]
impl Tailscale for Cli {
    async fn status(&self) -> Result<Node, String> {
        Ok(parse_status(&self.json(&["status", "--json"]).await?))
    }

    async fn serve_status(&self) -> Result<Value, String> {
        self.json(&["serve", "status", "--json"]).await
    }

    async fn serve(&self, https_port: u64, target: &str) -> Result<(), RemoteAccessProblem> {
        let https = format!("--https={https_port}");
        outcome(
            self.run(&["serve", "--bg", "--yes", &https, target], true)
                .await,
        )
    }

    async fn serve_off(&self, https_port: u64) -> Result<(), RemoteAccessProblem> {
        let https = format!("--https={https_port}");
        outcome(self.run(&["serve", &https, "off"], false).await)
    }
}

#[cfg(test)]
#[path = "tests/tailscale.rs"]
mod tests;
