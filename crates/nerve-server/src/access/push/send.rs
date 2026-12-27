//! One encrypted notification to a push service.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use nerve_contracts::PushSubscription;
use web_push_native::p256::PublicKey;
use web_push_native::{Auth, WebPushBuilder};

use super::vapid::VapidKeys;

/// Sent with each request (RFC 8292 `sub`). A fixed project address keeps the
/// owner's identity out of it.
const SUBJECT: &str = "https://github.com/nervekit/nerve";
/// A push that cannot arrive within a day is no longer news.
const TTL: Duration = Duration::from_secs(24 * 60 * 60);
const TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Urgency {
    Normal,
    High,
}

/// Carries only the status: push service errors can echo the secret endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the push service refused (HTTP {status:?})")]
pub struct SendError {
    pub status: Option<u16>,
}

impl SendError {
    /// The service forgot the subscription for good.
    pub fn gone(self) -> bool {
        matches!(self.status, Some(404 | 410))
    }
}

const UNUSABLE: SendError = SendError { status: None };

fn decode(value: &str) -> Result<Vec<u8>, SendError> {
    // Browsers and libraries differ in alphabet and padding.
    let value = value
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_");
    URL_SAFE_NO_PAD.decode(value).map_err(|_| UNUSABLE)
}

pub async fn send(
    client: &reqwest::Client,
    subscription: &PushSubscription,
    keys: &VapidKeys,
    payload: Vec<u8>,
    urgency: Urgency,
) -> Result<(), SendError> {
    let public =
        PublicKey::from_sec1_bytes(&decode(&subscription.keys.p256dh)?).map_err(|_| UNUSABLE)?;
    let auth: Auth = decode(&subscription.keys.auth)?
        .try_into()
        .map_err(|_| UNUSABLE)?;
    let endpoint = subscription.endpoint.parse().map_err(|_| UNUSABLE)?;
    let request = WebPushBuilder::new(endpoint, public, auth)
        .with_valid_duration(TTL)
        .with_vapid(&keys.pair, SUBJECT)
        .build(payload)
        .map_err(|_| UNUSABLE)?;
    let (parts, body) = request.into_parts();
    let mut outgoing = client
        .post(&subscription.endpoint)
        .timeout(TIMEOUT)
        .header(
            "Urgency",
            match urgency {
                Urgency::Normal => "normal",
                Urgency::High => "high",
            },
        )
        .body(body);
    for (name, value) in &parts.headers {
        outgoing = outgoing.header(name.as_str(), value.as_bytes());
    }
    let response = outgoing.send().await.map_err(|_| UNUSABLE)?;
    let status = response.status();
    if status.is_success() {
        Ok(())
    } else {
        Err(SendError {
            status: Some(status.as_u16()),
        })
    }
}
