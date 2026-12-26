//! `nerve-server pair [--purpose mobile|browser|desktop] [--ttl SECONDS]`.
//!
//! Gated by the file system like the local token: it authenticates to the running
//! daemon with `secrets/daemon-token`, over loopback.

use std::path::Path;

use anyhow::{Context, bail};
use nerve_contracts::{PairingCode, PairingCodeCreateRequest};
use nerve_storage::lease::DaemonFile;
use nerve_storage::paths::resolve_home;
use serde_json::{Value, json};

use crate::config::argument;

/// How a program on this machine reaches a home's server as its owner.
pub(super) struct LocalServer {
    pub url: String,
    pub token: String,
}

/// The server `daemon.json` names; it may have stopped since.
pub(super) fn local_server(home: &Path) -> Option<LocalServer> {
    let text = std::fs::read(home.join("daemon.json")).ok()?;
    let daemon = DaemonFile::parse(&serde_json::from_slice(&text).ok()?)?;
    // A copied home still names the server of the home it came from.
    let named = nerve_compat::path::realpath(&daemon.data_dir).ok()?;
    if named != nerve_compat::path::realpath(home).ok()? {
        return None;
    }
    // Without a token the server cannot open the home, and answers only why.
    let token = std::fs::read_to_string(home.join("secrets/daemon-token")).unwrap_or_default();
    Some(LocalServer {
        url: format!("http://127.0.0.1:{}", daemon.port),
        token: token.trim().to_owned(),
    })
}

fn request(args: &[String]) -> anyhow::Result<PairingCodeCreateRequest> {
    let mut body = json!({ "purpose": argument(args, "--purpose").unwrap_or("browser") });
    if let Some(ttl) = argument(args, "--ttl") {
        let ttl: u64 = ttl.parse().context("--ttl takes a number of seconds")?;
        body["ttlSeconds"] = ttl.into();
    }
    serde_json::from_value(body).context("--purpose is one of mobile, browser and desktop")
}

fn describe(code: &PairingCode, now_ms: i64) -> Vec<String> {
    let value = serde_json::to_value(code).unwrap_or_default();
    let expires = value["expiresAt"].as_f64().unwrap_or_default();
    let minutes = (((expires - now_ms as f64) / 60_000.0).round() as i64).max(1);
    let plural = if minutes == 1 { "" } else { "s" };
    let mut lines = vec![
        format!(
            "Pairing code: {}",
            value["code"].as_str().unwrap_or_default()
        ),
        format!("Valid for about {minutes} minute{plural}, single use."),
    ];
    let links = value["links"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    for link in links {
        let text = |key: &str| link[key].as_str().unwrap_or_default();
        lines.push(format!("Open ({}): {}", text("label"), text("url")));
    }
    if links.is_empty() {
        lines.push(
            "Open the Nerve web UI on the new device and choose “Pair this device”, \
             or scan the QR from Settings → Devices."
                .to_owned(),
        );
    }
    lines
}

/// A new pairing code of the server, made with the home's token.
pub(super) async fn create_code(
    server: &LocalServer,
    request: &PairingCodeCreateRequest,
) -> anyhow::Result<PairingCode> {
    let response = reqwest::Client::builder()
        .no_proxy()
        .build()?
        .post(format!("{}/api/access/pairing-codes", server.url))
        .bearer_auth(&server.token)
        .header("content-type", "application/json")
        .body(nerve_compat::json::stringify(request)?.into_bytes())
        .send()
        .await?;
    let status = response.status();
    let body = response.bytes().await?;
    if !status.is_success() {
        let payload: Value = serde_json::from_slice(&body).unwrap_or_default();
        match payload["error"]["message"].as_str() {
            Some(message) => bail!("{message}"),
            None => bail!("Request failed ({})", status.as_u16()),
        }
    }
    Ok(serde_json::from_slice(&body)?)
}

pub async fn run(args: &[String]) -> anyhow::Result<()> {
    let home = resolve_home(std::env::var_os("NERVE_HOME"));
    let Some(server) = local_server(&home) else {
        bail!("No running Nerve daemon found for this home. Start it first.");
    };
    let code = create_code(&server, &request(args)?).await?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
    for line in describe(&code, now.as_millis() as i64) {
        println!("{line}");
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/pair.rs"]
mod tests;
