//! The one resolver for HTTP and WebSocket credentials. Order: browser
//! isolation, public Funnel traffic, the local token, the throttle, a socket
//! ticket, a device credential. The Host guard ran before.

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::http::{HeaderMap, Method, StatusCode, header};
use futures::future::BoxFuture;
use serde_json::json;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use super::cookies;
use super::limiter::FailureLimiter;
use super::sockets::Tracked;
use crate::http::client::{ClientInfo, header_value};
use crate::http::cors::is_web_client_origin;
use crate::http::error::HttpError;

/// The throttle window of failed credentials.
const WINDOW: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Principal {
    /// This machine, by the daemon token.
    Local,
    Device {
        id: String,
        via: Via,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    Bearer,
    Cookie,
}

impl Principal {
    pub fn device_id(&self) -> Option<&str> {
        match self {
            Principal::Device { id, .. } => Some(id),
            Principal::Local => None,
        }
    }
}

/// A new credential the client must adopt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rotation {
    pub credential: String,
    pub via: Via,
    /// Unix milliseconds.
    pub expires_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceAuth {
    Accepted {
        id: String,
        rotated: Option<(String, i64)>,
    },
    /// A known device past its lifetime or idle limit.
    Expired,
    Unknown,
}

/// What the gate needs of the paired devices.
pub trait Devices: Send + Sync {
    fn authenticate<'a>(
        &'a self,
        credential: &'a str,
        client: &'a ClientInfo,
        user_agent: Option<&'a str>,
        allow_rotation: bool,
    ) -> BoxFuture<'a, DeviceAuth>;

    /// Who holds this single-use WebSocket ticket, while still paired.
    fn redeem_ticket<'a>(&'a self, ticket: &'a str) -> BoxFuture<'a, Option<Principal>>;

    /// Registers a socket of `principal`, so that revoking the credential ends it.
    fn track(&self, _principal: &Principal) -> Option<Tracked> {
        None
    }

    /// A credential that matched nothing, for the audit log.
    fn refused(&self, client: &ClientInfo, user_agent: Option<&str>);
}

/// No devices: the boot app before the access service exists.
pub struct NoDevices;

impl Devices for NoDevices {
    fn authenticate<'a>(
        &'a self,
        _: &'a str,
        _: &'a ClientInfo,
        _: Option<&'a str>,
        _: bool,
    ) -> BoxFuture<'a, DeviceAuth> {
        Box::pin(async { DeviceAuth::Unknown })
    }

    fn redeem_ticket<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Option<Principal>> {
        Box::pin(async { None })
    }

    fn refused(&self, _: &ClientInfo, _: Option<&str>) {}
}

/// The parts of a request the gate reads.
pub struct GateRequest<'a> {
    pub method: &'a Method,
    pub headers: &'a HeaderMap,
    pub client: &'a ClientInfo,
    /// A WebSocket upgrade, and its `ticket` query parameter.
    pub websocket: bool,
    pub ticket: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Admitted {
    /// `None` only on a public route reached without a usable credential.
    pub principal: Option<Principal>,
    pub rotation: Option<Rotation>,
}

type Token = Arc<dyn Fn() -> Option<String> + Send + Sync>;

pub struct AccessGate {
    local_token: Token,
    devices: Arc<dyn Devices>,
    limiter: FailureLimiter,
}

impl AccessGate {
    /// `local_token` reads the current token; `None` while the home has no usable one.
    pub fn new(
        local_token: impl Fn() -> Option<String> + Send + Sync + 'static,
        devices: Arc<dyn Devices>,
    ) -> Self {
        AccessGate {
            local_token: Arc::new(local_token),
            devices,
            limiter: FailureLimiter::new(20, 100, WINDOW),
        }
    }

    /// Held as long as a socket of `principal` is open.
    pub fn track(&self, principal: &Principal) -> Option<Tracked> {
        self.devices.track(principal)
    }

    /// `public` is a route that does its own authorization: a missing or wrong
    /// credential then gives no principal instead of a refusal.
    pub async fn authenticate(
        &self,
        request: GateRequest<'_>,
        public: bool,
    ) -> Result<Admitted, HttpError> {
        let GateRequest {
            method,
            headers,
            client,
            websocket,
            ticket,
        } = request;
        let anonymous = Admitted {
            principal: None,
            rotation: None,
        };
        let admit = |principal| Admitted {
            principal: Some(principal),
            rotation: None,
        };
        let origin = header_value(headers, header::ORIGIN.as_str());
        let site = header_value(headers, "sec-fetch-site");
        let same_origin_site = site.as_deref() == Some("same-origin");
        let other_origin = origin.as_deref() != Some(client.origin.as_str());
        // A page this daemon did not serve. Its cookies are the browser's, not
        // proof that the page was let in.
        let web_client = !same_origin_site
            && other_origin
            && origin.as_deref().is_some_and(is_web_client_origin);
        if !web_client && is_blocked_browser(origin.as_deref(), site.as_deref(), &client.origin) {
            return Err(forbidden("Cross-origin browser requests are not allowed."));
        }
        // Funnel adds this header: the request came from the public internet.
        if client.via_tunnel && headers.contains_key("tailscale-funnel-request") {
            return Err(forbidden(
                "Public Tailscale Funnel requests are not allowed.",
            ));
        }

        let bearer = bearer(headers);
        let cookies = if web_client {
            Vec::new()
        } else {
            cookies::parse(headers).map_err(|error| {
                HttpError::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "INTERNAL_ERROR",
                    error.to_string(),
                )
            })?
        };
        let session = cookies::get(&cookies, cookies::SECURE_SESSION)
            .or_else(|| cookies::get(&cookies, cookies::SESSION));
        let local_cookie = cookies::get(&cookies, cookies::LOCAL_TOKEN);
        let token = (self.local_token)();
        let is_local_token = |value: &str| token.as_deref().is_some_and(|t| tokens_equal(value, t));
        // A proxy that adds the local token must not make another page the owner.
        if web_client && bearer.as_deref().is_some_and(is_local_token) {
            return Err(forbidden(
                "The local token is not accepted from another origin.",
            ));
        }
        let ticket = ticket.filter(|_| websocket);
        if ticket.is_none() && bearer.is_none() && session.is_none() && local_cookie.is_none() {
            return if public {
                Ok(anonymous)
            } else {
                Err(unauthorized("Authentication required."))
            };
        }

        // Before the throttle: every client on this machine shares one address,
        // so a tab with a stale cookie would lock out the desktop app.
        if client.local_eligible
            && [bearer.as_deref(), local_cookie]
                .into_iter()
                .flatten()
                .any(is_local_token)
        {
            return Ok(admit(Principal::Local));
        }

        let now = Instant::now();
        if let Some(seconds) = self.limiter.check(&client.ip, now) {
            let mut error = HttpError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "RATE_LIMITED",
                "Too many failed authentication attempts.",
            );
            error.retry_after = Some(seconds);
            return Err(error);
        }

        let user_agent = header_value(headers, header::USER_AGENT.as_str());
        if let Some(ticket) = ticket.filter(|_| client.transport_ok)
            && let Some(holder) = self.devices.redeem_ticket(ticket).await
        {
            return Ok(admit(holder));
        }

        let candidates = [(bearer.as_deref(), Via::Bearer), (session, Via::Cookie)];
        let mut expired = false;
        for (credential, via) in candidates {
            let Some(credential) = credential.filter(|value| value.starts_with("nd_")) else {
                continue;
            };
            if !client.transport_ok {
                return Err(HttpError::new(
                    StatusCode::FORBIDDEN,
                    "TLS_REQUIRED",
                    "Device credentials are not accepted over plaintext connections. Use HTTPS.",
                ));
            }
            let safe = [Method::GET, Method::HEAD, Method::OPTIONS].contains(method);
            let same_origin_proof = same_origin_site || !other_origin;
            if via == Via::Cookie && (websocket || !safe) && !same_origin_proof {
                return Err(forbidden(
                    "Cookie-authenticated requests must be same-origin.",
                ));
            }
            match self
                .devices
                .authenticate(credential, client, user_agent.as_deref(), !websocket)
                .await
            {
                DeviceAuth::Accepted { id, rotated } => {
                    self.limiter.record_success(&client.ip);
                    return Ok(Admitted {
                        principal: Some(Principal::Device { id, via }),
                        rotation: rotated.map(|(credential, expires_at)| Rotation {
                            credential,
                            via,
                            expires_at,
                        }),
                    });
                }
                DeviceAuth::Expired => expired = true,
                DeviceAuth::Unknown => {}
            }
        }

        if public {
            return Ok(anonymous);
        }
        if expired {
            // Not a guessing attempt, so not counted.
            let mut error = unauthorized("This device's access has expired. Pair it again.");
            error.details = Some(Box::new(json!({ "reason": "device_expired" })));
            return Err(error);
        }
        self.limiter.record_failure(&client.ip, now);
        self.devices.refused(client, user_agent.as_deref());
        Err(unauthorized("Missing or invalid credential."))
    }
}

/// Browser isolation, before any credential: dev proxies may add bearers.
fn is_blocked_browser(origin: Option<&str>, site: Option<&str>, request_origin: &str) -> bool {
    match site {
        _ if origin == Some("null") => true,
        // Same-site is not same-origin: ports and sibling hosts can differ.
        Some("cross-site" | "same-site") => true,
        // Browsers set this forbidden header; proxies may rewrite host and scheme.
        Some("same-origin") => false,
        _ => origin.is_some_and(|origin| !origin.is_empty() && origin != request_origin),
    }
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    let value = header_value(headers, header::AUTHORIZATION.as_str())?;
    let value = value.trim();
    let (scheme, rest) = value.split_at_checked(6)?;
    let token = rest.trim_start();
    (scheme.eq_ignore_ascii_case("bearer") && token.len() < rest.len() && !token.is_empty())
        .then(|| token.to_owned())
}

/// Compares digests in constant time, so the length does not leak either.
pub(super) fn tokens_equal(left: &str, right: &str) -> bool {
    Sha256::digest(left.as_bytes())
        .ct_eq(&Sha256::digest(right.as_bytes()))
        .into()
}

fn forbidden(message: &str) -> HttpError {
    HttpError::new(StatusCode::FORBIDDEN, "FORBIDDEN", message)
}

fn unauthorized(message: &str) -> HttpError {
    HttpError::new(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", message)
}

#[cfg(test)]
#[path = "tests/gate.rs"]
mod tests;
