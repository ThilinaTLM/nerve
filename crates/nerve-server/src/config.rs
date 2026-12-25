//! What decides where the daemon listens, before any service exists.
//!
//! Area 04 resolves the whole application configuration from the saved settings;
//! until it offers that, only the defaults, environment and command line count.

use anyhow::{Context, bail};

const DEFAULT_HOST: &str = "127.0.0.1";
const DEFAULT_PORT: u16 = 3747;
const DEFAULT_HTTPS_PORT: u16 = 3748;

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
    /// `NERVE_OAUTH_REFRESH`; off leaves copied OAuth sign-ins untouched.
    pub oauth_refresh: bool,
    /// The port of mobile HTTPS, when `--mobile-https` or `NERVE_MOBILE_HTTPS`.
    pub mobile_https: Option<u16>,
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

fn port(raw: &str, source: &str) -> anyhow::Result<u16> {
    raw.trim()
        .parse()
        .ok()
        .filter(|port| *port > 0)
        .with_context(|| {
            format!(
                "Invalid {source}={}. Expected 1-65535.",
                serde_json::Value::from(raw)
            )
        })
}

pub fn resolve(args: &[String], env: impl Fn(&str) -> Option<String>) -> anyhow::Result<Bootstrap> {
    let set = |name: &str| {
        env(name)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    };
    let allow_remote = args.iter().any(|arg| arg == "--allow-remote")
        || boolean(&env, "NERVE_ALLOW_REMOTE")?.unwrap_or(false);
    let host = argument(args, "--host")
        .map(str::to_owned)
        .or_else(|| set("NERVE_HOST"))
        .unwrap_or_else(|| {
            if allow_remote {
                "0.0.0.0"
            } else {
                DEFAULT_HOST
            }
            .to_owned()
        });
    let port = match (argument(args, "--port"), set("NERVE_PORT")) {
        (Some(raw), _) => port(raw, "--port")?,
        (None, Some(raw)) => port(&raw, "NERVE_PORT")?,
        (None, None) => DEFAULT_PORT,
    };
    let mobile_https = args.iter().any(|arg| arg == "--mobile-https")
        || boolean(&env, "NERVE_MOBILE_HTTPS")?.unwrap_or(false);
    let https_port = match (argument(args, "--https-port"), set("NERVE_HTTPS_PORT")) {
        (Some(raw), _) => self::port(raw, "--https-port")?,
        (None, Some(raw)) => self::port(&raw, "NERVE_HTTPS_PORT")?,
        (None, None) => DEFAULT_HTTPS_PORT,
    };
    let loopback = host == "localhost"
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.to_canonical().is_loopback());
    if !allow_remote && !loopback {
        bail!(
            "Refusing to bind Nerve daemon to {host}. Enable remote connections in Settings or set NERVE_ALLOW_REMOTE=1."
        );
    }
    Ok(Bootstrap {
        host,
        port,
        allow_remote,
        allowed_hosts: env("NERVE_ALLOWED_HOSTS").unwrap_or_default(),
        oauth_refresh: oauth_refresh(&env)?,
        logging: boolean(&env, "NERVE_LOGGING_ENABLED")?.unwrap_or(false),
        mobile_https: mobile_https.then_some(https_port),
    })
}

#[cfg(test)]
#[path = "tests/config.rs"]
mod tests;
