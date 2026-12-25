//! The client side of one connection, without I/O: handshake, request
//! correlation and deadlines, heartbeat, and the reading of what the server
//! sends. The caller owns the socket, the timers and reconnecting.
//!
//! Incoming frames are read leniently: the server already validated them, and
//! a client must not drop a session over a field it does not know.

use std::collections::HashMap;
use std::time::Duration;

use nerve_contracts::{
    ErrorData, EventBatchData, EventNotifyData, GoodbyeData, NerveMessage, OPERATIONS,
    PeerDescriptor, PeerRole, ResponseData, SubscriptionUpdatedData, WelcomeData,
};
use serde_json::{Value, json};
use web_time::Instant;

use crate::STREAM_SUBSCRIPTION_CAPABILITY;
use crate::envelope::message;
use crate::ids::{dashed_id, iso_now};

pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

const REQUIRED: [&str; 3] = [
    "encoding.json",
    "event.notify",
    STREAM_SUBSCRIPTION_CAPABILITY,
];

fn server() -> PeerDescriptor {
    PeerDescriptor {
        role: PeerRole::WorkbenchServer,
        id: None,
        name: None,
        instance_id: None,
    }
}

fn frame(message: &NerveMessage) -> String {
    // An envelope of JSON values always serializes.
    nerve_compat::json::stringify(message).unwrap_or_default()
}

/// The `hello` that opens a session. It advertises every operation.
pub fn hello(source: &PeerDescriptor) -> String {
    let capabilities: Vec<String> = REQUIRED
        .iter()
        .map(|capability| capability.to_string())
        .chain(
            OPERATIONS
                .iter()
                .map(|spec| format!("operation.{}", spec.method)),
        )
        .collect();
    let data = json!({
        "requestedVersion": 1,
        "capabilities": capabilities,
        "requiredCapabilities": REQUIRED,
        "encodings": ["json"],
    });
    frame(&message("hello", &data, source, &server()))
}

/// Reads a frame of the handshake: the `welcome`, a refusal, or neither.
pub fn read_welcome(text: &str) -> Result<Option<WelcomeData>, String> {
    let message: NerveMessage = serde_json::from_str(text).map_err(|error| error.to_string())?;
    match message.kind.as_str() {
        "welcome" => serde_json::from_value(message.data)
            .map(Some)
            .map_err(|error| error.to_string()),
        "error" => {
            let error: ErrorData =
                serde_json::from_value(message.data).map_err(|error| error.to_string())?;
            Err(format!("handshake refused: {}", error.message))
        }
        _ => Ok(None),
    }
}

/// What a frame of a ready session means. `T` is what the caller attached to a
/// request.
#[derive(Debug)]
pub enum Incoming<T> {
    Response {
        tag: T,
        result: Result<Value, String>,
    },
    /// An `error`. `tag` names the request it answers, if one. With `lost` the
    /// session is over for that reason.
    Refused {
        tag: Option<T>,
        error: Option<ErrorData>,
        lost: Option<String>,
    },
    Events(EventBatchData),
    Notices(EventNotifyData),
    Subscribed(SubscriptionUpdatedData),
    /// The server ends the session.
    Goodbye(String),
    /// A frame that could not be read; the session goes on.
    Unreadable(String),
}

/// What is due now.
#[derive(Debug)]
pub struct Tick<T> {
    /// The server was silent for too long: the session is over.
    pub lost: bool,
    pub heartbeat: Option<String>,
    /// Requests that were not answered in time.
    pub expired: Vec<T>,
}

/// A ready session.
pub struct ClientSession<T> {
    source: PeerDescriptor,
    target: PeerDescriptor,
    session_id: String,
    heartbeat_interval: Duration,
    heartbeat_timeout: Duration,
    last_seen: Instant,
    last_heartbeat: Instant,
    /// In-flight requests by message id: deadline and tag.
    pending: HashMap<String, (Instant, T)>,
}

impl<T> ClientSession<T> {
    /// The session `welcome` opened, and the `ready` frame to answer with.
    pub fn open(source: PeerDescriptor, welcome: WelcomeData, now: Instant) -> (Self, String) {
        let session = Self {
            source,
            target: welcome.accepting_peer,
            session_id: welcome.session_id,
            heartbeat_interval: Duration::from_millis(welcome.heartbeat.interval_ms),
            heartbeat_timeout: Duration::from_millis(welcome.heartbeat.timeout_ms),
            last_seen: now,
            last_heartbeat: now,
            pending: HashMap::new(),
        };
        let ready = session.send("ready", &json!({ "sessionId": session.session_id }));
        (session, ready)
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    /// How often to call [`Self::tick`].
    pub fn check_interval(&self) -> Duration {
        self.heartbeat_interval
            .min(Duration::from_secs(5))
            .max(Duration::from_secs(1))
    }

    fn send(&self, kind: &str, data: &Value) -> String {
        frame(&message(kind, data, &self.source, &self.target))
    }

    /// The frame of a request. An operation without params gets `None`: it is
    /// refused when it gets `null`.
    pub fn request(&mut self, method: &str, params: Value, tag: T, now: Instant) -> String {
        let mut data = json!({
            "method": method,
            "timeoutMs": REQUEST_TIMEOUT.as_millis() as u64,
        });
        if !params.is_null() {
            data["params"] = params;
        }
        let message = message("request", &data, &self.source, &self.target);
        self.pending
            .insert(message.id.clone(), (now + REQUEST_TIMEOUT, tag));
        frame(&message)
    }

    /// Replaces the subscribed streams with `(stream, processed sequence)`.
    pub fn subscribe<'a>(&self, streams: impl IntoIterator<Item = (&'a str, u64)>) -> String {
        let streams: Vec<Value> = streams
            .into_iter()
            .map(|(stream, seq)| json!({ "stream": stream, "processedSeq": seq }))
            .collect();
        self.send(
            "stream.subscription.set",
            &json!({
                "sessionId": self.session_id,
                "subscriptionId": dashed_id("sub"),
                "streams": streams,
            }),
        )
    }

    pub fn goodbye(&self) -> String {
        self.send(
            "goodbye",
            &json!({ "sessionId": self.session_id, "reason": "client_closing" }),
        )
    }

    pub fn receive(&mut self, text: &str, now: Instant) -> Option<Incoming<T>> {
        self.last_seen = now;
        let message: NerveMessage = match serde_json::from_str(text) {
            Ok(message) => message,
            Err(error) => {
                return Some(Incoming::Unreadable(format!("undecodable frame: {error}")));
            }
        };
        let correlation = message.reply_to.or(message.correlation_id);
        let mut answered = || correlation.as_ref().and_then(|id| self.pending.remove(id));
        match message.kind.as_str() {
            "response" => {
                let (_, tag) = answered()?;
                let result = serde_json::from_value::<ResponseData>(message.data)
                    .map(|data| data.result)
                    .map_err(|error| error.to_string());
                Some(Incoming::Response { tag, result })
            }
            "error" => {
                let tag = answered().map(|(_, tag)| tag);
                let error = serde_json::from_value::<ErrorData>(message.data).ok();
                let lost = error
                    .as_ref()
                    .filter(|error| error.close == Some(true))
                    .map(|error| format!("{:?}: {}", error.code, error.message));
                Some(Incoming::Refused { tag, error, lost })
            }
            "event.batch" => Some(match serde_json::from_value(message.data) {
                Ok(batch) => Incoming::Events(batch),
                Err(error) => Incoming::Unreadable(format!("bad event.batch: {error}")),
            }),
            "event.notify" => Some(match serde_json::from_value(message.data) {
                Ok(notify) => Incoming::Notices(notify),
                Err(error) => Incoming::Unreadable(format!("bad event.notify: {error}")),
            }),
            "stream.subscription.updated" => serde_json::from_value(message.data)
                .ok()
                .map(Incoming::Subscribed),
            "goodbye" => Some(Incoming::Goodbye(
                serde_json::from_value::<GoodbyeData>(message.data)
                    .map(|data| format!("daemon said goodbye: {:?}", data.reason))
                    .unwrap_or_else(|_| "daemon said goodbye".into()),
            )),
            _ => None,
        }
    }

    pub fn tick(&mut self, now: Instant) -> Tick<T> {
        if now.duration_since(self.last_seen) > self.heartbeat_timeout {
            return Tick {
                lost: true,
                heartbeat: None,
                expired: Vec::new(),
            };
        }
        let heartbeat =
            (now.duration_since(self.last_heartbeat) >= self.heartbeat_interval).then(|| {
                self.last_heartbeat = now;
                self.send(
                    "heartbeat",
                    &json!({ "sessionId": self.session_id, "sentAt": iso_now() }),
                )
            });
        let expired: Vec<String> = self
            .pending
            .iter()
            .filter(|(_, (deadline, _))| *deadline <= now)
            .map(|(id, _)| id.clone())
            .collect();
        Tick {
            lost: false,
            heartbeat,
            expired: expired
                .iter()
                .filter_map(|id| self.pending.remove(id).map(|(_, tag)| tag))
                .collect(),
        }
    }

    /// The requests still in flight, when the session is lost.
    pub fn drain(&mut self) -> Vec<T> {
        self.pending.drain().map(|(_, (_, tag))| tag).collect()
    }
}

#[cfg(test)]
#[path = "tests/client.rs"]
mod tests;
