//! Words and choices for Remote access (the web's `tunnel-view.ts`,
//! `pairing-url.ts`, `device-format.ts`, `access-activity.ts` and
//! `access-errors.ts`).

use chrono::{Local, TimeZone as _};
use serde_json::Value;

pub const DOWNLOAD_URL: &str = "https://tailscale.com/download";
pub const ADMIN_DNS_URL: &str = "https://login.tailscale.com/admin/dns";

/// The kinds of client, as a method's tooltip lists them.
pub const CLIENTS: [&str; 3] = ["Web browser", "Android app", "Desktop app"];

/// A way of remote access, in the order the page offers them. The server has a
/// transport for each (`nerve-server/src/remote`).
pub struct Method {
    /// `RemoteAccessMethod` on the wire.
    pub id: &'static str,
    pub label: &'static str,
    /// One line, so that the page keeps its height when the choice changes.
    pub description: &'static str,
    /// What else to know, for the tooltip.
    pub more: Option<&'static str>,
    /// Which of [`CLIENTS`] can use it.
    pub clients: [bool; 3],
}

pub const METHODS: [Method; 3] = [
    Method {
        id: "lan",
        label: "Same network",
        description: "Over your Wi-Fi or home network. Each device installs Nerve's certificate once.",
        more: None,
        clients: [true, true, true],
    },
    Method {
        id: "iroh",
        label: "Direct (iroh)",
        description: "From anywhere, with nothing else to install. Only for the Nerve apps, not for browsers.",
        more: Some(
            "Public relays help the devices connect: they see IP addresses, never the content.",
        ),
        clients: [false, true, true],
    },
    Method {
        id: "tailscale",
        label: "Tailscale",
        description: "From anywhere, over your Tailscale network. Needs Tailscale on this computer and on each device.",
        more: None,
        clients: [true, true, true],
    },
];

impl Method {
    /// What the method is and who can use it: a title, then lines.
    pub fn tooltip(&self) -> String {
        let list = |wanted: bool| {
            let clients = CLIENTS.iter().zip(self.clients);
            let listed = clients.filter(|(_, works)| *works == wanted);
            let names: Vec<&str> = listed.map(|(client, _)| *client).collect();
            names.join(", ")
        };
        let mut text = format!("{}\n{}", self.label, self.description);
        if let Some(more) = self.more {
            text += &format!("\n{more}");
        }
        text += &format!("\nWorks with: {}", list(true));
        if self.clients.contains(&false) {
            text += &format!("\nDoes not work with: {}", list(false));
        }
        text
    }
}

/// The remote access line of the phone's settings, which cannot change it.
/// `remote` is the daemon's `RemoteAccessStatus`.
pub fn phone_access_summary(remote: &Value) -> String {
    let label = METHODS
        .iter()
        .find(|method| remote["method"] == method.id)
        .map_or("On", |method| method.label);
    match remote["status"]["state"].as_str() {
        None | Some("off") => "Off. Turn on in Nerve on a computer.".into(),
        Some("ready") => label.into(),
        Some(_) => format!("{label} \u{b7} {}", describe(remote).summary),
    }
}

/// How the chosen method is doing, and what to do about a problem.
#[derive(Debug, Default, PartialEq)]
pub struct StatusView {
    pub ready: bool,
    pub off: bool,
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

fn problem(summary: &str) -> StatusView {
    StatusView {
        warning: true,
        summary: summary.into(),
        ..StatusView::default()
    }
}

/// `remote` is the daemon's `RemoteAccessStatus`, or null before it is known.
pub fn describe(remote: &Value) -> StatusView {
    let status = &remote["status"];
    let plain = |summary: &str| StatusView {
        summary: summary.into(),
        ..StatusView::default()
    };
    match status["state"].as_str() {
        Some("starting") => plain("Starting…"),
        Some("certificate") => StatusView {
            detail: Some("This can take up to a minute the first time.".into()),
            ..plain("Getting a certificate…")
        },
        Some("ready") => StatusView {
            ready: true,
            detail: Some("Paired devices can connect now.".into()),
            ..plain("Ready")
        },
        Some("problem") if remote["method"] == "tailscale" => describe_problem(&status["problem"]),
        Some("problem") => {
            let value = &status["problem"];
            match value["code"].as_str() {
                Some("port_in_use") => StatusView {
                    retry: true,
                    ..problem(&format!(
                        "Another program uses port {}. Choose another port.",
                        value["httpsPort"]
                    ))
                },
                _ => StatusView {
                    detail: value["detail"].as_str().map(Into::into),
                    retry: true,
                    ..problem("Other devices can't connect.")
                },
            }
        }
        _ => StatusView {
            off: true,
            ..plain("Off")
        },
    }
}

fn describe_problem(value: &Value) -> StatusView {
    let port = value["httpsPort"].as_u64().unwrap_or(443);
    let retrying = |view: StatusView| StatusView {
        retry: true,
        ..view
    };
    match value["code"].as_str().unwrap_or_default() {
        "not_installed" => retrying(StatusView {
            link: Some(("Download Tailscale", DOWNLOAD_URL.into())),
            ..problem("Tailscale is not installed.")
        }),
        "not_running" => retrying(problem("Start Tailscale and sign in.")),
        "no_magic_dns" => retrying(StatusView {
            detail: Some("Turn on MagicDNS in the Tailscale admin console.".into()),
            link: Some(("Open admin console", ADMIN_DNS_URL.into())),
            ..problem("MagicDNS is off for your tailnet.")
        }),
        "serve_not_enabled" => retrying(StatusView {
            link: Some((
                "Enable Serve",
                value["approvalUrl"]
                    .as_str()
                    .unwrap_or(ADMIN_DNS_URL)
                    .into(),
            )),
            ..problem("Tailscale Serve is not enabled for your tailnet.")
        }),
        "permission_denied" => retrying(StatusView {
            detail: Some("Run this command in a terminal, then try again.".into()),
            command: Some("sudo tailscale set --operator=$USER".into()),
            ..problem("Tailscale needs a one-time permission.")
        }),
        "port_in_use" => problem(&format!(
            "Another service uses port {port} on Tailscale. Choose another port."
        )),
        "funnel_enabled" => retrying(StatusView {
            detail: Some(
                "Private access has to stay private. Turn Funnel off, then try again.".into(),
            ),
            command: Some(format!("tailscale funnel --https={port} off")),
            ..problem("Tailscale Funnel exposes this port to the public internet.")
        }),
        "entry_changed" => retrying(problem("The Tailscale Serve setup changed.")),
        "command_failed" => retrying(StatusView {
            detail: value["detail"].as_str().map(Into::into),
            ..problem("Tailscale returned an error.")
        }),
        _ => retrying(problem("Private access has a problem.")),
    }
}

/// Whether `origin` is the computer this client runs on.
pub fn is_this_computer(origin: &str) -> bool {
    url::Url::parse(origin).is_ok_and(|url| {
        let host = url.host_str().unwrap_or_default();
        matches!(host, "localhost" | "127.0.0.1" | "[::1]")
    })
}

/// The links a second device can open. The code is in the URL fragment,
/// which is never sent to servers. Without any network link that is `origin`,
/// the address this client talks to, if another device could pair there.
pub fn pairing_links(code: &Value, origin: &str) -> Vec<Value> {
    if let Some(links) = code["links"].as_array().filter(|links| !links.is_empty()) {
        return links.clone();
    }
    let reachable = origin.starts_with("https://") && !is_this_computer(origin);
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
