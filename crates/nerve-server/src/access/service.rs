//! Devices, pairing codes, tickets, sockets, audit and the local token. The
//! routes and the CLI go through here; the gate asks it about devices.

use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use axum::http::StatusCode;
use futures::future::BoxFuture;
use nerve_contracts::{
    AccessAuditEvent, AccessAuditEventType, AccessPrincipalKind, AccessSession,
    AccessSessionPairingBlockedReason, CredentialDelivery, Device, DeviceGrant, DeviceKind,
    DeviceMethod, DeviceView, PairingCode, PairingLink, PairingLinkKind, PairingPurpose,
};
use nerve_storage::paths::HomePaths;
use nerve_storage::token;

use super::audit::AuditLog;
use super::clock::Clock;
use super::cookies;
use super::devices::{DeviceError, DeviceStore, NewDevice, Verdict};
use super::gate::{AccessGate, DeviceAuth, Devices, Principal, tokens_equal};
use super::limiter::FailureLimiter;
use super::pairing::{PairingCodes, Redeem};
use super::push::PushService;
use super::sockets::{DeviceSockets, Tracked};
use super::tickets::SocketTickets;
use crate::http::client::ClientInfo;
use crate::http::error::HttpError;

/// Who must hear about devices coming and going.
pub trait AccessNotifier: Send + Sync {
    fn device_paired(&self, device: &Device);
    /// `reason` is `revoked`, `logout` or `all`.
    fn device_revoked(&self, id: &str, reason: &'static str);
    fn local_token_rotated(&self, token: &str);
}

/// An origin a phone can open.
#[derive(Debug, Clone)]
pub struct ShareOrigin {
    pub kind: PairingLinkKind,
    pub label: String,
    pub origin: String,
    /// Where `/mobile-setup` is served; `None` when no certificate is needed.
    pub setup_origin: Option<String>,
}

/// Addresses that only exist while the tunnel or mobile HTTPS run.
pub trait ShareOrigins: Send + Sync {
    /// The private tunnel's origin while it serves requests.
    fn tunnel(&self) -> Option<String>;
    fn lan(&self) -> Vec<ShareOrigin>;
    /// The `iroh://` address while apps can connect there.
    fn iroh(&self) -> Option<String>;
}

/// The client of a request, for the audit log.
#[derive(Debug, Clone, Copy)]
pub struct RequestMeta<'a> {
    pub client: &'a ClientInfo,
    pub user_agent: Option<&'a str>,
}

#[derive(Debug)]
pub struct IssuedGrant {
    pub grant: DeviceGrant,
    /// `Set-Cookie`, when the credential travels in a cookie.
    pub cookie: Option<String>,
}

fn internal(error: impl std::fmt::Display) -> HttpError {
    HttpError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        "INTERNAL_ERROR",
        error.to_string(),
    )
}

fn device_not_found() -> HttpError {
    HttpError::new(
        StatusCode::NOT_FOUND,
        "DEVICE_NOT_FOUND",
        "Device not found.",
    )
}

fn event(type_: AccessAuditEventType, at: i64) -> AccessAuditEvent {
    AccessAuditEvent {
        at: at as f64,
        type_,
        device_id: None,
        device_name: None,
        ip: None,
        user_agent: None,
        detail: None,
    }
}

pub struct AccessService {
    home: std::path::PathBuf,
    now: Clock,
    pub devices: Arc<DeviceStore>,
    pub push: PushService,
    pub pairing: PairingCodes,
    pub audit: Arc<AuditLog>,
    pub sockets: DeviceSockets,
    tickets: SocketTickets,
    local_token: Arc<Mutex<String>>,
    /// Throttles `?token=` links.
    links: FailureLimiter,
    public_url: Option<url::Url>,
    notifier: OnceLock<Arc<dyn AccessNotifier>>,
    origins: OnceLock<Arc<dyn ShareOrigins>>,
}

impl AccessService {
    pub async fn open(
        home: &Path,
        local_token: String,
        public_url: Option<url::Url>,
        now: Clock,
    ) -> Result<Arc<Self>, DeviceError> {
        let paths = HomePaths::new(home);
        let devices = Arc::new(DeviceStore::open(paths.devices, now.clone()).await?);
        let vapid = paths.secrets.join("vapid-keys.json");
        let push = PushService::new(devices.clone(), vapid, now.clone());
        Ok(Arc::new(AccessService {
            home: home.to_owned(),
            devices,
            push,
            pairing: PairingCodes::default(),
            audit: Arc::new(AuditLog::new(paths.access_audit)),
            sockets: DeviceSockets::default(),
            tickets: SocketTickets::default(),
            local_token: Arc::new(Mutex::new(local_token)),
            links: FailureLimiter::new(10, 30, std::time::Duration::from_secs(600)),
            public_url,
            now,
            notifier: OnceLock::new(),
            origins: OnceLock::new(),
        }))
    }

    pub fn bind(&self, notifier: Arc<dyn AccessNotifier>, origins: Arc<dyn ShareOrigins>) {
        let _ = self.notifier.set(notifier);
        let _ = self.origins.set(origins);
    }

    pub fn gate(self: &Arc<Self>) -> Arc<AccessGate> {
        let token = self.local_token.clone();
        Arc::new(AccessGate::new(
            move || Some(token.lock().unwrap_or_else(|e| e.into_inner()).clone()),
            self.clone(),
        ))
    }

    pub fn public_url(&self) -> Option<&url::Url> {
        self.public_url.as_ref()
    }

    fn public_origin(&self) -> Option<String> {
        self.public_url
            .as_ref()
            .map(|url| url.origin().ascii_serialization())
    }

    pub fn session(&self, principal: Option<&Principal>, client: &ClientInfo) -> AccessSession {
        AccessSession {
            authenticated: principal.is_some(),
            principal: match principal {
                Some(Principal::Local) => AccessPrincipalKind::Local,
                Some(Principal::Device { .. }) => AccessPrincipalKind::Device,
                None => AccessPrincipalKind::None,
            },
            device: principal
                .and_then(Principal::device_id)
                .and_then(|id| self.devices.get(id)),
            secure_transport: client.secure || client.transport_ok,
            pairing_available: client.transport_ok,
            pairing_blocked_reason: (!client.transport_ok)
                .then_some(AccessSessionPairingBlockedReason::PlaintextTransport),
            public_url: self.public_origin(),
        }
    }

    /// Whether an app with this key may connect over iroh: it is paired, or a
    /// pairing code is waiting to be used. Everyone else is turned away before
    /// they can send a request.
    pub fn admits_iroh_key(&self, key: &str) -> bool {
        self.devices.knows_iroh_key(key) || self.pairing.pending((self.now)()) > 0
    }

    pub fn issue_ticket(&self, principal: Principal) -> Result<String, HttpError> {
        self.tickets
            .issue(principal, (self.now)())
            .map_err(internal)
    }

    /// A new code with every link that currently leads here.
    pub fn create_pairing_code(
        &self,
        purpose: PairingPurpose,
        ttl_seconds: u64,
    ) -> Result<PairingCode, HttpError> {
        let code = self
            .pairing
            .create(purpose, ttl_seconds, (self.now)())
            .map_err(internal)?;
        let fragment = format!("/#pair={}", code.code);
        let link = |kind, label: &str, origin: &str, setup_url| PairingLink {
            kind,
            label: label.to_owned(),
            url: format!("{origin}{fragment}"),
            setup_url,
        };
        let mut links = Vec::new();
        let origins = self.origins.get();
        // Trusted HTTPS with no certificate to install: the best link when on.
        if let Some(tunnel) = origins.and_then(|o| o.tunnel()) {
            links.push(link(
                PairingLinkKind::Tunnel,
                "Tailscale (private HTTPS)",
                &tunnel,
                None,
            ));
        }
        let public = self.public_origin();
        if let Some(public) = &public {
            links.push(link(PairingLinkKind::Public, "Public URL", public, None));
        }
        for share in origins.map(|o| o.lan()).unwrap_or_default() {
            if Some(&share.origin) == public.as_ref() {
                continue;
            }
            let setup = share
                .setup_origin
                .map(|origin| format!("{origin}/mobile-setup#pair={}", code.code));
            links.push(link(share.kind, &share.label, &share.origin, setup));
        }
        // Last: only the apps can open it, not a phone's camera or browser.
        if let Some(address) = origins.and_then(|o| o.iroh()) {
            links.push(link(
                PairingLinkKind::Iroh,
                "Direct (Nerve app)",
                &address,
                None,
            ));
        }
        Ok(PairingCode {
            code: code.code,
            expires_at: code.expires_at as f64,
            purpose: code.purpose,
            links,
        })
    }

    /// Creates a device and records it.
    async fn issue(
        &self,
        name: &str,
        kind: DeviceKind,
        method: DeviceMethod,
        delivery: CredentialDelivery,
        meta: RequestMeta<'_>,
    ) -> Result<IssuedGrant, HttpError> {
        let detail = serde_json::to_value(method)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned));
        let (device, credential) = self
            .devices
            .create(NewDevice {
                name,
                kind,
                method,
                ip: Some(&meta.client.ip),
                user_agent: meta.user_agent,
                iroh_key: meta.client.iroh_key.as_deref(),
            })
            .await
            .map_err(internal)?;
        if let Some(notifier) = self.notifier.get() {
            notifier.device_paired(&device);
        }
        self.audit
            .record(AccessAuditEvent {
                device_id: Some(device.id.clone()),
                device_name: Some(device.name.clone()),
                ip: Some(meta.client.ip.clone()),
                user_agent: meta.user_agent.map(str::to_owned),
                detail,
                ..event(AccessAuditEventType::Pair, (self.now)())
            })
            .await;
        if delivery == CredentialDelivery::Bearer {
            let grant = DeviceGrant {
                device,
                credential: Some(credential),
            };
            return Ok(IssuedGrant {
                grant,
                cookie: None,
            });
        }
        let expires = cookies::http_date(device.expires_at as i64)
            .ok_or_else(|| internal("The expiry is out of range."))?;
        let cookie = cookies::session(&credential, &expires, meta.client.secure);
        Ok(IssuedGrant {
            grant: DeviceGrant {
                device,
                credential: None,
            },
            cookie: Some(cookie),
        })
    }

    pub async fn redeem_pairing(
        &self,
        code: &str,
        name: &str,
        kind: DeviceKind,
        delivery: CredentialDelivery,
        meta: RequestMeta<'_>,
    ) -> Result<IssuedGrant, HttpError> {
        if !meta.client.transport_ok {
            return Err(HttpError::new(
                StatusCode::FORBIDDEN,
                "TLS_REQUIRED",
                "Pairing is only available over HTTPS (or on this machine). Enable mobile HTTPS or use a TLS reverse proxy.",
            ));
        }
        match self.pairing.redeem(code, &meta.client.ip, (self.now)()) {
            Redeem::Ok(_) => {
                self.issue(name, kind, DeviceMethod::Pairing, delivery, meta)
                    .await
            }
            Redeem::Invalid => {
                self.failed(meta, "pairing:invalid").await;
                Err(HttpError::new(
                    StatusCode::BAD_REQUEST,
                    "PAIRING_CODE_INVALID",
                    "This pairing code is invalid, expired or already used.",
                ))
            }
            Redeem::RateLimited { retry_after } => {
                self.failed(meta, "pairing:rate_limited").await;
                let mut error = HttpError::new(
                    StatusCode::TOO_MANY_REQUESTS,
                    "RATE_LIMITED",
                    "Too many failed attempts. Try again later.",
                );
                error.retry_after = Some(retry_after);
                Err(error)
            }
        }
    }

    /// An old `?token=` link: from this machine, with the current token, it
    /// pairs a device with a cookie. `None` when the page is served as is.
    pub async fn redeem_link(&self, token: &str, meta: RequestMeta<'_>) -> Option<IssuedGrant> {
        if !meta.client.local_eligible {
            return None;
        }
        let ip = &meta.client.ip;
        let now = std::time::Instant::now();
        if self.links.check(ip, now).is_some() {
            return None;
        }
        let current = self
            .local_token
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if !tokens_equal(token, &current) {
            self.links.record_failure(ip, now);
            self.failed(meta, "legacy_token").await;
            return None;
        }
        let agent = meta.user_agent.unwrap_or_default().to_lowercase();
        let mobile = ["mobile", "android", "iphone", "ipad"]
            .iter()
            .any(|word| agent.contains(word));
        let kind = if mobile {
            DeviceKind::Mobile
        } else {
            DeviceKind::Browser
        };
        self.issue(
            "Legacy link",
            kind,
            DeviceMethod::LegacyToken,
            CredentialDelivery::Cookie,
            meta,
        )
        .await
        .map_err(|error| tracing::warn!("cannot redeem a token link: {}", error.message))
        .ok()
    }

    /// The pairing code a first remote start prints, while nothing is paired.
    pub fn first_run_code(&self, remote: bool) -> Option<PairingCode> {
        if (!remote && self.public_url.is_none()) || self.devices.active_count() > 0 {
            return None;
        }
        self.create_pairing_code(PairingPurpose::Browser, 600)
            .map_err(|error| tracing::warn!("cannot create a pairing code: {}", error.message))
            .ok()
    }

    async fn failed(&self, meta: RequestMeta<'_>, detail: &str) {
        self.audit
            .record(AccessAuditEvent {
                ip: Some(meta.client.ip.clone()),
                user_agent: meta.user_agent.map(str::to_owned),
                detail: Some(detail.to_owned()),
                ..event(AccessAuditEventType::Failed, (self.now)())
            })
            .await;
    }

    pub fn list_devices(&self, current: Option<&str>) -> Vec<DeviceView> {
        self.devices.list(current)
    }

    pub async fn rename_device(&self, id: &str, name: &str) -> Result<Device, HttpError> {
        self.devices
            .rename(id, name)
            .await
            .map_err(internal)?
            .ok_or_else(device_not_found)
    }

    pub async fn revoke_device(
        &self,
        id: &str,
        reason: &'static str,
        meta: RequestMeta<'_>,
    ) -> Result<(), HttpError> {
        let device = self
            .devices
            .revoke(id)
            .await
            .map_err(internal)?
            .ok_or_else(device_not_found)?;
        self.sockets.close_device(id);
        if let Some(notifier) = self.notifier.get() {
            notifier.device_revoked(id, reason);
        }
        self.audit
            .record(AccessAuditEvent {
                device_id: Some(device.id),
                device_name: Some(device.name),
                ip: Some(meta.client.ip.clone()),
                detail: Some(reason.to_owned()),
                ..event(AccessAuditEventType::Revoked, (self.now)())
            })
            .await;
        Ok(())
    }

    pub async fn revoke_all(
        &self,
        keep: Option<&str>,
        meta: RequestMeta<'_>,
    ) -> Result<usize, HttpError> {
        let removed = self.devices.revoke_all(keep).await.map_err(internal)?;
        self.sockets.close_all(keep);
        if let Some(notifier) = self.notifier.get() {
            for device in &removed {
                notifier.device_revoked(&device.id, "all");
            }
        }
        self.audit
            .record(AccessAuditEvent {
                ip: Some(meta.client.ip.clone()),
                detail: Some(format!("all ({})", removed.len())),
                ..event(AccessAuditEventType::Revoked, (self.now)())
            })
            .await;
        Ok(removed.len())
    }

    pub async fn clear_audit(&self, by: Option<&str>, meta: RequestMeta<'_>) {
        let device = by.and_then(|id| self.devices.get(id));
        let name = device
            .as_ref()
            .map_or_else(|| "This computer".to_owned(), |d| d.name.clone());
        self.audit
            .clear(AccessAuditEvent {
                device_id: device.map(|d| d.id),
                device_name: Some(name),
                ip: Some(meta.client.ip.clone()),
                user_agent: meta.user_agent.map(str::to_owned),
                ..event(AccessAuditEventType::Cleared, (self.now)())
            })
            .await;
    }

    /// Replaces `secrets/daemon-token` and ends the sockets that used it.
    /// Returns when it happened.
    pub async fn rotate_local_token(&self, meta: RequestMeta<'_>) -> Result<i64, HttpError> {
        let token = token::rotate_local_token(&self.home)
            .await
            .map_err(internal)?;
        *self.local_token.lock().unwrap_or_else(|e| e.into_inner()) = token.clone();
        if let Some(notifier) = self.notifier.get() {
            notifier.local_token_rotated(&token);
        }
        self.sockets.close_local();
        let now = (self.now)();
        self.audit
            .record(AccessAuditEvent {
                ip: Some(meta.client.ip.clone()),
                ..event(AccessAuditEventType::LocalTokenRotated, now)
            })
            .await;
        Ok(now)
    }
}

impl Devices for AccessService {
    fn authenticate<'a>(
        &'a self,
        credential: &'a str,
        client: &'a ClientInfo,
        user_agent: Option<&'a str>,
        allow_rotation: bool,
    ) -> BoxFuture<'a, DeviceAuth> {
        Box::pin(async move {
            let verdict = self
                .devices
                .authenticate(
                    credential,
                    Some(&client.ip),
                    user_agent,
                    client.iroh_key.as_deref(),
                    allow_rotation,
                )
                .await;
            match verdict {
                Ok(Verdict::Ok { device, rotated }) => DeviceAuth::Accepted {
                    rotated: rotated.map(|secret| (secret, device.expires_at as i64)),
                    id: device.id,
                },
                Ok(Verdict::Expired) => DeviceAuth::Expired,
                Ok(Verdict::Malformed | Verdict::Unknown) => DeviceAuth::Unknown,
                Err(error) => {
                    tracing::error!(%error, "could not check a device credential");
                    DeviceAuth::Unknown
                }
            }
        })
    }

    fn redeem_ticket<'a>(&'a self, ticket: &'a str) -> BoxFuture<'a, Option<Principal>> {
        Box::pin(async move {
            let principal = self.tickets.redeem(ticket, (self.now)())?;
            // The device may have been removed since.
            match principal.device_id() {
                Some(id) if self.devices.get(id).is_none() => None,
                _ => Some(principal),
            }
        })
    }

    fn track(&self, principal: &Principal) -> Option<Tracked> {
        Some(self.sockets.track(principal))
    }

    fn refused(&self, client: &ClientInfo, user_agent: Option<&str>) {
        let audit = self.audit.clone();
        let entry = AccessAuditEvent {
            ip: Some(client.ip.clone()),
            user_agent: user_agent.map(str::to_owned),
            detail: Some("invalid_credential".to_owned()),
            ..event(AccessAuditEventType::Failed, (self.now)())
        };
        tokio::spawn(async move { audit.record(entry).await });
    }
}
