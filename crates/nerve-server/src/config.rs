//! What decides where the daemon listens, before any service exists: the saved
//! settings under the environment and command line, resolved by `nerve-config`.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, bail};
use nerve_config::home::application::{ResolveOptions, resolve_application_configuration};
use nerve_config::home::resources::HostFacts;
use nerve_config::home::{HomeSettings, defaults};
use nerve_contracts::Settings;
use nerve_core::Limits;
use nerve_storage::paths::HomePaths;

use crate::http::client::PeerMatcher;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bootstrap {
    pub host: String,
    /// 0 picks a free port.
    pub port: u16,
    pub allow_remote: bool,
    /// `NERVE_ALLOWED_HOSTS`.
    pub allowed_hosts: String,
    /// `NERVE_LOGGING_ENABLED`: the application log and its routes.
    pub logging: bool,
    /// Performance diagnostics.
    pub performance: bool,
    /// `NERVE_OAUTH_REFRESH`; off leaves copied OAuth sign-ins untouched.
    pub oauth_refresh: bool,
    /// The port of mobile HTTPS, when it is on.
    pub mobile_https: Option<u16>,
    /// The origin behind a reverse proxy.
    pub public_url: Option<url::Url>,
    /// Checked addresses and ranges of that proxy.
    pub trust_proxy_peers: Vec<String>,
    pub limits: Limits,
    /// Agent commands that run at once.
    pub commands: usize,
}

/// `name=value` or `name value`, as the old server reads its arguments.
pub fn argument<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .find_map(|arg| arg.strip_prefix(name)?.strip_prefix('='))
        .or_else(|| {
            let index = args.iter().position(|arg| arg == name)?;
            args.get(index + 1).map(String::as_str)
        })
        .filter(|value| !value.is_empty())
}

fn boolean(env: &impl Fn(&str) -> Option<String>, name: &str) -> anyhow::Result<Option<bool>> {
    let Some(raw) = env(name).filter(|raw| !raw.trim().is_empty()) else {
        return Ok(None);
    };
    match raw.to_lowercase().as_str() {
        "1" | "true" => Ok(Some(true)),
        "0" | "false" => Ok(Some(false)),
        _ => bail!(
            "Invalid {name}={}. Expected 1, 0, true, or false.",
            serde_json::Value::from(raw)
        ),
    }
}

/// A safety switch, so it takes `off` and `on` besides the usual values, and
/// anything else stops the start instead of leaving the refresh on.
fn oauth_refresh(env: &impl Fn(&str) -> Option<String>) -> anyhow::Result<bool> {
    const NAME: &str = "NERVE_OAUTH_REFRESH";
    match env(NAME).map(|raw| raw.trim().to_lowercase()).as_deref() {
        Some("off") => Ok(false),
        Some("on") => Ok(true),
        _ => Ok(boolean(env, NAME)?.unwrap_or(true)),
    }
}

/// `process.platform` as the reference names it.
pub fn platform() -> &'static str {
    match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        other => other,
    }
}

pub fn check_peers(peers: &[String]) -> Result<(), String> {
    PeerMatcher::new(peers)
        .map(drop)
        .map_err(|error| error.to_string())
}

/// The saved settings of a current home; any other home, or unreadable settings,
/// gives the defaults. Creates and writes nothing.
pub async fn saved_settings(home: &Path) -> anyhow::Result<Settings> {
    let current = matches!(
        nerve_storage::home::inspect_home(home),
        Ok(nerve_storage::home::HomeInspection::Current(_))
    );
    let settings = HomeSettings::new(HomePaths::new(home));
    match settings.initialize_settings(current).await {
        Ok(saved) => Ok(saved),
        Err(_) => {
            serde_json::from_value(defaults::SETTINGS.clone()).context("the default settings")
        }
    }
}

pub fn resolve(
    args: &[String],
    env: &HashMap<String, String>,
    home: &Path,
    settings: &Settings,
) -> anyhow::Result<Bootstrap> {
    let get = |name: &str| env.get(name).cloned();
    let values = resolve_application_configuration(ResolveOptions {
        settings,
        env,
        argv: args,
        data_dir: &home.to_string_lossy(),
        platform: platform(),
        development: false,
        packaged: None,
        active: None,
        host: HostFacts::detect(),
        peers: &check_peers,
    })?
    .values;
    let host = values.host;
    let loopback = host == "localhost"
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.to_canonical().is_loopback());
    if !values.allow_remote && !loopback {
        bail!(
            "Refusing to bind Nerve daemon to {host}. Enable remote connections in Settings or set NERVE_ALLOW_REMOTE=1."
        );
    }
    let public_url = Some(values.public_url)
        .filter(|url| !url.is_empty())
        .map(|url| {
            let parsed = url::Url::parse(&url)?;
            // A saved value is checked here; the variable and flag already were.
            if !matches!(parsed.scheme(), "http" | "https") {
                bail!("network.publicUrl must be http(s): {url}");
            }
            Ok(parsed)
        })
        .transpose()?;
    Ok(Bootstrap {
        host,
        port: values.port,
        allow_remote: values.allow_remote,
        allowed_hosts: get("NERVE_ALLOWED_HOSTS").unwrap_or_default(),
        oauth_refresh: oauth_refresh(&get)?,
        logging: values.logging_enabled,
        performance: values.performance_enabled,
        mobile_https: values.mobile_https.then_some(values.https_port),
        public_url,
        trust_proxy_peers: values.trust_proxy_peers,
        limits: Limits {
            model_runs: values.max_concurrent_model_runs as usize,
            parallel_tools: values.max_parallel_tools_per_run as usize,
        },
        commands: values.max_active_processes as usize,
    })
}

#[cfg(test)]
#[path = "tests/config.rs"]
mod tests;
