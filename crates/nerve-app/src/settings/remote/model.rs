//! Words and choices for Remote access (the web's `tunnel-view.ts`,
//! `pairing-url.ts`, `device-format.ts`, `access-activity.ts` and
//! `access-errors.ts`).

use chrono::{Local, TimeZone as _};
use serde_json::Value;

pub const DOWNLOAD_URL: &str = "https://tailscale.com/download";
pub const ADMIN_DNS_URL: &str = "https://login.tailscale.com/admin/dns";

/// The private access line of the phone's settings, which cannot change it.
pub fn phone_access_summary(tunnel: &Value, iroh: &Value) -> String {
    match iroh["state"].as_str() {
        Some("ready") if tunnel["state"] != "ready" => "Direct access on".into(),
        _ => phone_tunnel_summary(tunnel),
    }
}

fn phone_tunnel_summary(status: &Value) -> String {
    match status["state"].as_str() {
        None | Some("off") => "Off. Turn on in Nerve on a computer.".into(),
        Some("starting") => "Starting\u{2026}".into(),
        Some("certificate") => "Getting a certificate\u{2026}".into(),
        Some("ready") => {
            let url = status["url"].as_str().unwrap_or_default();
            let address = url.split_once("://").map_or(url, |(_, rest)| rest);
            let host = address.split('/').next().unwrap_or_default();
            format!("Private access on \u{b7} {host}")
        }
        Some(_) => format!("Problem: {}", describe_tunnel(status).summary),
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct TunnelView {
    pub warning: bool,
    pub summary: String,
    pub detail: Option<String>,
    /// A one-time command to copy.
    pub command: Option<String>,
    /// A page that fixes the problem: label and address.
    pub link: Option<(&'static str, String)>,
    /// "Try again": saving the same settings makes the daemon retry.
    pub retry: bool,
}

fn problem(summary: &str) -> TunnelView {
    TunnelView {
        warning: true,
        summary: summary.into(),
        ..TunnelView::default()
    }
}

/// `status` is the daemon's `TunnelStatus`, or null before it is known.
pub fn describe_tunnel(status: &Value) -> TunnelView {
    let plain = |summary: &str| TunnelView {
        summary: summary.into(),
        ..TunnelView::default()
    };
    match status["state"].as_str() {
        Some("starting") => plain("Starting…"),
        Some("certificate") => TunnelView {
            detail: Some("This can take up to a minute the first time.".into()),
            ..plain("Getting a certificate…")
        },
        Some("ready") => plain("Connected"),
        Some("problem") => describe_problem(&status["problem"]),
        _ => plain("Off"),
    }
}

/// `status` is the daemon's `IrohStatus`, or null before it is known.
pub fn describe_iroh(status: &Value) -> TunnelView {
    let summary = match status["state"].as_str() {
        Some("starting") => "Starting…",
        Some("ready") => "Ready. Pair an app below.",
        Some("problem") => {
            return TunnelView {
                detail: status["detail"].as_str().map(Into::into),
                retry: true,
                ..problem("Direct access is not available.")
            };
        }
        _ => "Off",
    };
    TunnelView {
        summary: summary.into(),
        ..TunnelView::default()
    }
}

fn describe_problem(value: &Value) -> TunnelView {
    let port = value["httpsPort"].as_u64().unwrap_or(443);
    let retrying = |view: TunnelView| TunnelView {
        retry: true,
        ..view
    };
    match value["code"].as_str().unwrap_or_default() {
        "not_installed" => retrying(TunnelView {
            link: Some(("Download Tailscale", DOWNLOAD_URL.into())),
            ..problem("Tailscale is not installed.")
        }),
        "not_running" => retrying(problem("Start Tailscale and sign in.")),
        "no_magic_dns" => retrying(TunnelView {
            detail: Some("Turn on MagicDNS in the Tailscale admin console.".into()),
            link: Some(("Open admin console", ADMIN_DNS_URL.into())),
            ..problem("MagicDNS is off for your tailnet.")
        }),
        "serve_not_enabled" => retrying(TunnelView {
            link: Some((
                "Enable Serve",
                value["approvalUrl"]
                    .as_str()
                    .unwrap_or(ADMIN_DNS_URL)
                    .into(),
            )),
            ..problem("Tailscale Serve is not enabled for your tailnet.")
        }),
        "permission_denied" => retrying(TunnelView {
            detail: Some("Run this command in a terminal, then try again.".into()),
            command: Some("sudo tailscale set --operator=$USER".into()),
            ..problem("Tailscale needs a one-time permission.")
        }),
        "port_in_use" => problem(&format!(
            "Another service uses port {port} on Tailscale. Choose another port."
        )),
        "funnel_enabled" => retrying(TunnelView {
            detail: Some(
                "Private access has to stay private. Turn Funnel off, then try again.".into(),
            ),
            command: Some(format!("tailscale funnel --https={port} off")),
            ..problem("Tailscale Funnel exposes this port to the public internet.")
        }),
        "entry_changed" => retrying(problem("The Tailscale Serve setup changed.")),
        "command_failed" => retrying(TunnelView {
            detail: value["detail"].as_str().map(Into::into),
            ..problem("Tailscale returned an error.")
        }),
        _ => retrying(problem("Private access has a problem.")),
    }
}

/// The links a second device can open. The code is in the URL fragment,
/// which is never sent to servers. Without any network link that is `origin`,
/// the address this client talks to, if another device could pair there.
pub fn pairing_links(code: &Value, origin: &str) -> Vec<Value> {
    if let Some(links) = code["links"].as_array().filter(|links| !links.is_empty()) {
        return links.clone();
    }
    let reachable = url::Url::parse(origin).is_ok_and(|url| {
        let host = url.host_str().unwrap_or_default();
        url.scheme() == "https" && !matches!(host, "localhost" | "127.0.0.1" | "[::1]")
    });
    if !reachable {
        return Vec::new();
    }
    vec![serde_json::json!({
        "kind": "other",
        "label": "This address",
        "url": format!("{origin}/#pair={}", code["code"].as_str().unwrap_or_default()),
    })]
}

/// The server's address in a pairing link, to type or paste next to the code.
pub fn link_address(link: &Value) -> &str {
    let url = link["url"].as_str().unwrap_or_default();
    url.split('#')
        .next()
        .unwrap_or_default()
        .trim_end_matches('/')
}

/// The remembered network, else the private tunnel, else the address this
/// client uses, else the daemon's best link.
pub fn default_link(links: &[Value], remembered: Option<&str>, origin: &str) -> usize {
    let find = |matches: &dyn Fn(&Value) -> bool| links.iter().position(matches);
    find(&|link| link["label"].as_str() == remembered && remembered.is_some())
        .or_else(|| find(&|link| link["kind"] == "tunnel"))
        .or_else(|| {
            find(&|link| {
                link["url"]
                    .as_str()
                    .is_some_and(|url| url.starts_with(&format!("{origin}/")))
            })
        })
        .unwrap_or(0)
}

pub fn last_seen(at: i64, now: i64) -> String {
    const MINUTE: i64 = 60_000;
    let age = now - at;
    match () {
        _ if age < MINUTE => "just now".into(),
        _ if age < 60 * MINUTE => format!("{} min ago", age / MINUTE),
        _ if age < 24 * 60 * MINUTE => format!("{} h ago", age / (60 * MINUTE)),
        _ if age < 60 * 24 * 60 * MINUTE => format!("{} d ago", age / (24 * 60 * MINUTE)),
        _ => date(at),
    }
}

pub fn date(at: i64) -> String {
    Local
        .timestamp_millis_opt(at)
        .single()
        .map(|t| t.format("%b %-d, %Y").to_string())
        .unwrap_or_default()
}

pub fn date_time(at: i64) -> String {
    Local
        .timestamp_millis_opt(at)
        .single()
        .map(|t| t.format("%b %-d, %Y, %-I:%M:%S %p").to_string())
        .unwrap_or_default()
}

pub fn method_label(method: &str) -> &str {
    match method {
        "pairing" => "Pairing code",
        "passkey" => "Passkey",
        "legacy-token" => "Legacy link",
        other => other,
    }
}

pub fn kind_label(kind: &str) -> &str {
    match kind {
        "browser" => "Browser",
        "mobile" => "Phone",
        "desktop" => "Desktop",
        "cli" => "CLI",
        other => other,
    }
}

pub fn audit_label(event: &Value) -> String {
    let kind = event["type"].as_str().unwrap_or_default();
    let label = match kind {
        "pair" => "Device paired",
        "login" => "Passkey sign-in",
        "failed" => "Failed attempt",
        "revoked" => "Device revoked",
        "rotated" => "Credential rotated",
        "passkey_registered" => "Passkey added",
        "passkey_removed" => "Passkey removed",
        "reset" => "Access reset",
        "local_token_rotated" => "Local token rotated",
        "legacy_bearer" => "Legacy token used remotely",
        "cleared" => "Activity cleared",
        other => other,
    };
    match event["deviceName"].as_str() {
        Some(name) if kind == "cleared" => format!("{label} by {name}"),
        Some(name) => format!("{label}: {name}"),
        None => label.into(),
    }
}

/// Failed attempts and legacy-token use deserve attention.
pub fn audit_warns(event: &Value) -> bool {
    matches!(event["type"].as_str(), Some("failed" | "legacy_bearer"))
}

/// Events shown when Recent activity opens, and each Show more adds.
pub const FIRST_PAGE: usize = 10;
pub const MORE_PAGE: usize = 50;
const MAX_EVENTS: usize = 500;

/// How many events to ask for to show `shown`: one extra reveals whether
/// more exist.
pub fn activity_limit(shown: usize) -> usize {
    (shown + 1).min(MAX_EVENTS)
}

pub fn has_more(fetched: usize, shown: usize) -> bool {
    fetched > shown && shown < MAX_EVENTS
}

/// The page's words for a refused access request.
pub fn describe_error(code: Option<&str>, message: &str) -> String {
    let known = match code {
        Some("TLS_REQUIRED") => {
            "This connection is not encrypted, so devices can't be paired over it. Open Nerve through its HTTPS address."
        }
        Some("LOCAL_ONLY") => "This action is only available on the computer running Nerve.",
        Some("DEVICE_NOT_FOUND") => "That device is no longer registered.",
        Some("UNAUTHORIZED") => "You're signed out.",
        Some("FORBIDDEN") => "This device isn't allowed to do that.",
        Some("MISDIRECTED_REQUEST") => {
            "Nerve doesn't serve this address. Use the address shown on your computer."
        }
        Some("RATE_LIMITED") => "Too many attempts. Wait a little and try again.",
        _ if message.is_empty() => "The request failed.",
        _ => message,
    };
    known.into()
}

#[cfg(test)]
#[path = "tests/model.rs"]
mod tests;
