//! A daemon on another machine, reached at its URL with a device credential:
//! the one a one-time pairing code was redeemed for, kept per origin in a
//! [`CredentialStore`] so the code is needed once.

use std::sync::{Arc, RwLock};
use std::time::Duration;

use anyhow::{Context as _, Result, anyhow, bail};
use serde_json::{Value, json};

use crate::DaemonTarget;
use crate::http::native::agent_for;
use crate::version::{accepts_version, refusal as refusal_of_version};

/// How long the pairing and credential checks wait.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

const MISSING_CREDENTIAL: &str = concat!(
    "This desktop is not paired with the remote daemon. Create a code \
in Nerve (Settings \u{2192} Remote access, or `npx @nervekit/server@",
    env!("CARGO_PKG_VERSION"),
    " pair` on the host) and start with --connect <url> --pair-code <CODE>."
);

/// Where device credentials are kept between runs.
pub trait CredentialStore: Send + Sync {
    fn load(&self, origin: &str) -> Option<String>;
    fn save(&self, origin: &str, credential: &str);
    fn forget(&self, origin: &str);
}

/// The origin and current credential of a remote daemon. The daemon replaces
/// the credential from time to time; every clone of the target sees that.
pub struct RemoteServer {
    origin: String,
    credential: RwLock<String>,
    store: Arc<dyn CredentialStore>,
}

impl std::fmt::Debug for RemoteServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the credential.
        f.debug_struct("RemoteServer")
            .field("origin", &self.origin)
            .finish_non_exhaustive()
    }
}

impl RemoteServer {
    pub(crate) fn new(origin: String, credential: String, store: Arc<dyn CredentialStore>) -> Self {
        Self {
            origin,
            credential: RwLock::new(credential),
            store,
        }
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub(crate) fn credential(&self) -> String {
        self.credential
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Why a session ends for good once the daemon refuses the credential
    /// (revoked or expired): retrying would only lock this address out.
    pub(crate) fn signed_out(&self) -> String {
        format!(
            "The device credential for {} was rejected. {MISSING_CREDENTIAL}",
            self.origin
        )
    }

    /// Takes and stores the credential the daemon replaced the current one with.
    pub(crate) fn rotate(&self, credential: &str) {
        {
            let mut current = self.credential.write().unwrap_or_else(|e| e.into_inner());
            if credential.is_empty() || *current == credential {
                return;
            }
            *current = credential.to_string();
        }
        self.store.save(&self.origin, credential);
    }
}

/// The origin of a `--connect` URL.
pub fn normalize_remote_url(raw: &str) -> Result<String> {
    let url = url::Url::parse(raw).map_err(|_| anyhow!("Invalid URL: {raw}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        bail!("Remote daemon URL must use http:// or https://.");
    }
    Ok(url.origin().ascii_serialization())
}

/// A target for the daemon at `url`, after checking that it accepts a
/// credential: the stored one, else the one `pair_code` is redeemed for.
/// Blocks on the network.
pub fn connect_remote(
    url: &str,
    pair_code: Option<&str>,
    device_name: &str,
    store: Arc<dyn CredentialStore>,
) -> Result<DaemonTarget> {
    let origin = normalize_remote_url(url)?;
    let pair_code = pair_code.map(str::trim).filter(|code| !code.is_empty());
    let unreachable = || anyhow!("Could not connect to remote Nerve daemon at {origin}.");
    let target = |credential: String| {
        DaemonTarget::Server(Arc::new(RemoteServer::new(
            origin.clone(),
            credential,
            store.clone(),
        )))
    };
    let stored = store.load(&origin);
    let had_stored = stored.is_some();
    if let Some(credential) = stored {
        let target = target(credential);
        match health(&target) {
            Ok(status) if (200..300).contains(&status) => {
                check_version(&target)?;
                if pair_code.is_some() {
                    tracing::info!(
                        "Ignoring --pair-code: this desktop is already paired with the remote daemon"
                    );
                }
                return Ok(target);
            }
            Ok(401) => {
                tracing::warn!(
                    "The stored device credential was rejected; it was revoked or expired"
                );
                store.forget(&origin);
            }
            Ok(_) => return Err(unreachable()),
            Err(e) => return Err(e.context(unreachable())),
        }
    }
    let Some(code) = pair_code else {
        if had_stored {
            bail!("The device credential for {origin} was rejected. {MISSING_CREDENTIAL}");
        }
        bail!("{MISSING_CREDENTIAL}");
    };
    let credential = redeem(&origin, code, device_name)
        .context("Could not pair with the remote Nerve daemon")?;
    let target = target(credential.clone());
    match health(&target) {
        Ok(status) if (200..300).contains(&status) => {}
        _ => return Err(unreachable()),
    }
    store.save(&origin, &credential);
    check_version(&target)?;
    Ok(target)
}

/// Client and daemon must be the same Nerve version.
fn check_version(target: &DaemonTarget) -> Result<()> {
    let version = crate::http::daemon_version(target, REQUEST_TIMEOUT)?;
    if !accepts_version(&version) {
        bail!(refusal_of_version(&version));
    }
    Ok(())
}

/// The status of an authenticated health check.
fn health(target: &DaemonTarget) -> Result<u16> {
    crate::http::health_status(target, REQUEST_TIMEOUT)
}

/// Redeems a one-time pairing code for a bearer device credential.
fn redeem(origin: &str, code: &str, device_name: &str) -> Result<String> {
    let url = format!("{origin}/api/access/pair");
    let body = json!({
        "code": code,
        "deviceName": device_name,
        "kind": "desktop",
        "delivery": "bearer",
    });
    let mut reply = agent_for(&url, REQUEST_TIMEOUT)
        .post(&url)
        .content_type("application/json")
        .send(serde_json::to_vec(&body)?.as_slice())
        .map_err(|e| anyhow!("Could not reach the Nerve daemon at {origin}: {e}"))?;
    let status = reply.status().as_u16();
    let retry_after = reply
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let text = reply.body_mut().read_to_string().unwrap_or_default();
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        bail!("{}", refusal(status, &body, retry_after.as_deref()));
    }
    body["credential"]
        .as_str()
        .filter(|c| !c.is_empty())
        .map(str::to_string)
        .context("The daemon did not return a device credential.")
}

/// What a refused access call says.
fn refusal(status: u16, body: &Value, retry_after: Option<&str>) -> String {
    let message = body["error"]["message"].as_str().map_or_else(
        || format!("Request failed with status {status}."),
        str::to_string,
    );
    match retry_after {
        Some(seconds) if body["error"]["code"] == "RATE_LIMITED" => {
            format!("{message} Try again in {seconds} seconds.")
        }
        _ => message,
    }
}

#[cfg(test)]
#[path = "tests/remote.rs"]
mod tests;
