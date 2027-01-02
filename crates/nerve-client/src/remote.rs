//! A daemon on another machine, reached at its URL with a device credential:
//! the one a one-time pairing code was redeemed for, kept per origin in a
//! [`CredentialStore`] so the code is needed once.

use std::sync::{Arc, RwLock};
use std::time::Duration;

use anyhow::{Context as _, Result, anyhow, bail};
use nerve_iroh::{Address, Link, SecretKey};
use serde_json::{Value, json};

use crate::DaemonTarget;
use crate::http::iroh::agent_over;
use crate::http::native::agent_for;
use crate::version::{WrongVersion, accepts_version};

/// How long the pairing and credential checks wait.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const IROH_TIMEOUT: Duration = Duration::from_secs(30);

const MISSING_CREDENTIAL: &str = concat!(
    "This desktop is not paired with the remote daemon. Create a code \
in Nerve (Settings \u{2192} Remote access, or `npx @nervekit/server@",
    env!("CARGO_PKG_VERSION"),
    " pair` on the host) and start with --connect <url> --pair-code <CODE>."
);

/// What this app's own iroh key is stored under, next to the credentials.
const IROH_KEY: &str = "iroh-key";
/// The host of requests that travel over iroh. It is never looked up.
const IROH_HOST: &str = "http://nerve.iroh";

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
    /// Carries the requests to an `iroh://` origin.
    link: Option<Arc<Link>>,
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
    pub(crate) fn new(
        origin: String,
        link: Option<Arc<Link>>,
        credential: String,
        store: Arc<dyn CredentialStore>,
    ) -> Self {
        Self {
            origin,
            link,
            credential: RwLock::new(credential),
            store,
        }
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub(crate) fn link(&self) -> Option<&Arc<Link>> {
        self.link.as_ref()
    }

    /// What the URLs of requests start with.
    pub(crate) fn base(&self) -> &str {
        base(&self.origin, self.link.is_some())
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

fn base(origin: &str, iroh: bool) -> &str {
    if iroh { IROH_HOST } else { origin }
}

/// This app's key. The server ties the credential to it.
fn iroh_key(store: &dyn CredentialStore) -> SecretKey {
    if let Some(key) = store.load(IROH_KEY).and_then(|key| SecretKey::parse(&key)) {
        return key;
    }
    let key = SecretKey::generate();
    store.save(IROH_KEY, &key.to_hex());
    key
}

/// The origin of a `--connect` URL: a web origin or an `iroh://` address.
pub fn normalize_remote_url(raw: &str) -> Result<String> {
    if Address::is(raw) {
        return Ok(raw.parse::<Address>()?.to_string());
    }
    let url = url::Url::parse(raw).map_err(|_| anyhow!("Invalid URL: {raw}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        bail!("Remote daemon URL must use https://, http:// or iroh://.");
    }
    Ok(url.origin().ascii_serialization())
}

/// A target for the daemon at `url`, after checking that it accepts a
/// credential: the stored one, else the one `pair_code` is redeemed for.
/// Fails with [`WrongVersion`] when the daemon accepted this app, whose
/// credential is then stored, but is of another version.
/// Blocks on the network.
pub fn connect_remote(
    url: &str,
    pair_code: Option<&str>,
    device_name: &str,
    store: Arc<dyn CredentialStore>,
) -> Result<DaemonTarget> {
    let origin = normalize_remote_url(url)?;
    let link = match Address::is(&origin) {
        true => Some(Arc::new(Link::new(origin.parse()?, iroh_key(&*store)))),
        false => None,
    };
    let pair_code = pair_code.map(str::trim).filter(|code| !code.is_empty());
    let unreachable = || anyhow!("Could not connect to remote Nerve daemon at {origin}.");
    let target = |credential: String| {
        DaemonTarget::Server(Arc::new(RemoteServer::new(
            origin.clone(),
            link.clone(),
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
    let credential = redeem(&origin, link.as_ref(), code, device_name)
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
    let server = crate::http::daemon_version(target, REQUEST_TIMEOUT)?;
    if !accepts_version(&server) {
        bail!(WrongVersion { server });
    }
    Ok(())
}

/// The status of an authenticated health check. A server that closes the iroh
/// connection because it does not know this app has refused the credential too.
fn health(target: &DaemonTarget) -> Result<u16> {
    let status = crate::http::health_status(target, timeout(target.link().is_some()));
    match target.link() {
        Some(link) if status.is_err() && link.refused() => Ok(401),
        _ => status,
    }
}

/// The first request over iroh also has to find the server.
fn timeout(iroh: bool) -> Duration {
    if iroh { IROH_TIMEOUT } else { REQUEST_TIMEOUT }
}

/// Redeems a one-time pairing code for a bearer device credential.
fn redeem(origin: &str, link: Option<&Arc<Link>>, code: &str, device_name: &str) -> Result<String> {
    let url = format!("{}/api/access/pair", base(origin, link.is_some()));
    let body = json!({
        "code": code,
        "deviceName": device_name,
        "kind": "desktop",
        "delivery": "bearer",
    });
    let timeout = timeout(link.is_some());
    let agent = match link {
        Some(link) => agent_over(link.clone(), timeout),
        None => agent_for(&url, timeout),
    };
    let mut reply = agent
        .post(&url)
        .content_type("application/json")
        .send(serde_json::to_vec(&body)?.as_slice())
        .map_err(|e| match link {
            // It lets strangers in only while a code is waiting.
            Some(link) if link.refused() => {
                anyhow!("This pairing code has expired. Create a new one.")
            }
            _ => anyhow!("Could not reach the Nerve daemon at {origin}: {e}"),
        })?;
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
