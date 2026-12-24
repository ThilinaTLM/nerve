//! The connection actor: connect, handshake, heartbeat, RPC correlation,
//! stream delivery and reconnect with backoff. The same on every platform;
//! the socket, timers and where the actor runs come from `native.rs` or
//! `web.rs`.

use std::collections::HashMap;
use std::pin::pin;
use std::time::Duration;

use futures::channel::{mpsc as fmpsc, oneshot};
use nerve_contracts::{
    ErrorData, EventBatchData, EventNotifyData, GoodbyeData, Operation, ResponseData,
    SubscriptionUpdatedData, WelcomeData,
};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use web_time::Instant;

use crate::discovery::DaemonTarget;
use crate::envelope::{client_peer, decode, envelope, message_id, now, peer_json};

#[cfg(not(target_family = "wasm"))]
mod native;
#[cfg(target_family = "wasm")]
mod web;

#[cfg(not(target_family = "wasm"))]
use native as platform;
#[cfg(target_family = "wasm")]
use web as platform;
#[cfg(target_family = "wasm")]
pub use web::sleep;

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_BACKOFF: Duration = Duration::from_secs(10);
/// How often to retry while the daemon is not up yet (no `daemon.json`,
/// refused, or still starting). Cheap loopback checks, so no backoff: the
/// session opens as soon as the daemon is ready.
const UNREACHABLE_POLL: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, thiserror::Error)]
pub enum ClientError {
    #[error("not connected to the daemon")]
    NotConnected,
    #[error("the connection closed before the daemon answered")]
    Disconnected,
    #[error("the daemon did not answer in time")]
    Timeout,
    #[error("{code}: {message}")]
    Protocol {
        code: String,
        message: String,
        /// What the operation adds to its failure (an invalid pattern's column).
        details: serde_json::Map<String, Value>,
    },
    #[error("unexpected response shape: {0}")]
    Decode(String),
}

/// What the client reports to the app.
#[derive(Debug, Clone)]
pub enum ClientEvent {
    Connecting,
    /// A session is ready. Reload state and re-subscribe: notices are not
    /// replayed and subscriptions do not survive a reconnect.
    Connected {
        session_id: String,
    },
    Disconnected {
        reason: String,
        retry_in: Duration,
    },
    /// An `event.notify` event (`conversation.changed`, `conversation.live`, …).
    Notice {
        event_type: String,
        data: Value,
    },
    /// Sequenced events from a subscribed stream (`conv/<id>`).
    StreamEvents {
        stream: String,
        events: Vec<StreamEvent>,
    },
    SubscriptionUpdated(SubscriptionUpdatedData),
}

#[derive(Debug, Clone)]
pub struct StreamEvent {
    pub seq: u64,
    pub event_type: String,
    pub data: Value,
}

/// A stream and the last sequence the app has applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamCursor {
    pub stream: String,
    pub processed_seq: u64,
}

/// The daemon's two protocol channels. Conversation state and agent
/// configuration live on `Conversations`; project tools (mention search,
/// profiles, providers, prompt suggestions, dictation) on `Workbench`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Conversations,
    Workbench,
}

impl Channel {
    fn path(self) -> &'static str {
        match self {
            Channel::Conversations => "/ws/conversations",
            Channel::Workbench => "/ws/workbench",
        }
    }
}

enum Command {
    Request {
        method: &'static str,
        params: Value,
        reply: oneshot::Sender<Result<Value, ClientError>>,
    },
    Subscribe(Vec<StreamCursor>),
}

/// A handle to the connection. Cheap to clone; dropping every handle closes it.
#[derive(Clone)]
pub struct Client {
    commands: mpsc::UnboundedSender<Command>,
}

impl Client {
    /// Starts the connection: on its own thread on the desktop, as a task in
    /// a browser. Events (including connection state) arrive on the returned
    /// receiver.
    pub fn connect(
        target: DaemonTarget,
        channel: Channel,
    ) -> (Client, fmpsc::UnboundedReceiver<ClientEvent>) {
        let (commands, command_rx) = mpsc::unbounded_channel();
        let (events, event_rx) = fmpsc::unbounded();
        platform::spawn(
            format!("nerve-client{}", channel.path().replace('/', "-")),
            move || run(target, channel, command_rx, events),
        );
        (Client { commands }, event_rx)
    }

    /// A client without a connection: every call fails with
    /// [`ClientError::NotConnected`]. For tests that feed events themselves.
    pub fn offline() -> Client {
        let (commands, _) = mpsc::unbounded_channel();
        Client { commands }
    }

    /// Calls an operation and decodes its typed result.
    pub async fn request<O: Operation>(
        &self,
        params: &O::Params,
    ) -> Result<O::Result, ClientError> {
        let params =
            serde_json::to_value(params).map_err(|e| ClientError::Decode(e.to_string()))?;
        let (reply, rx) = oneshot::channel();
        self.commands
            .send(Command::Request {
                method: O::METHOD,
                params,
                reply,
            })
            .map_err(|_| ClientError::NotConnected)?;
        let value = rx.await.map_err(|_| ClientError::Disconnected)??;
        serde_path_to_error::deserialize(value).map_err(|e| {
            ClientError::Decode(format!("{} at {}: {}", O::METHOD, e.path(), e.inner()))
        })
    }

    /// Calls an operation with JSON params and result. For sparse documents
    /// edited by JSON pointer (agent settings), where the typed form adds nothing.
    pub async fn request_json<O: Operation>(&self, params: Value) -> Result<Value, ClientError> {
        let (reply, rx) = oneshot::channel();
        self.commands
            .send(Command::Request {
                method: O::METHOD,
                params,
                reply,
            })
            .map_err(|_| ClientError::NotConnected)?;
        rx.await.map_err(|_| ClientError::Disconnected)?
    }

    /// Replaces the set of subscribed streams (the server's model is a full set).
    pub fn subscribe(&self, cursors: Vec<StreamCursor>) {
        let _ = self.commands.send(Command::Subscribe(cursors));
    }
}

type Reply = oneshot::Sender<Result<Value, ClientError>>;
/// In-flight requests by message id: method, deadline, reply.
type Pending = HashMap<String, (&'static str, Instant, Reply)>;

enum ConnectError {
    /// The daemon is not up (yet): retry at [`UNREACHABLE_POLL`].
    Unreachable(String),
    Failed(String),
}

enum SessionEnd {
    /// Every client handle was dropped.
    Shutdown,
    Lost {
        reason: String,
        was_ready: bool,
        /// The daemon is not up (yet): retry at [`UNREACHABLE_POLL`].
        unreachable: bool,
    },
}

async fn run(
    target: DaemonTarget,
    channel: Channel,
    mut commands: mpsc::UnboundedReceiver<Command>,
    events: fmpsc::UnboundedSender<ClientEvent>,
) {
    let client_id = crate::create_id("cli");
    let instance_id = crate::create_id("tab");
    let mut backoff = Duration::from_millis(500);
    // The last loss reported, so polling does not repeat the same event.
    let mut reported: Option<String> = None;
    loop {
        if reported.is_none() {
            let _ = events.unbounded_send(ClientEvent::Connecting);
        }
        match session(
            &target,
            channel,
            &client_id,
            &instance_id,
            &mut commands,
            &events,
        )
        .await
        {
            SessionEnd::Shutdown => return,
            SessionEnd::Lost {
                reason,
                was_ready,
                unreachable,
            } => {
                if was_ready {
                    backoff = Duration::from_millis(500);
                    reported = None;
                }
                let delay = if unreachable {
                    UNREACHABLE_POLL
                } else {
                    backoff
                };
                if reported.as_deref() != Some(reason.as_str()) {
                    log::warn!("nerve-client: {reason}; retrying in {delay:?}");
                    let _ = events.unbounded_send(ClientEvent::Disconnected {
                        reason: reason.clone(),
                        retry_in: delay,
                    });
                    reported = Some(reason);
                }
                // While waiting, answer requests at once instead of queueing them.
                let mut deadline = pin!(platform::sleep(delay));
                loop {
                    tokio::select! {
                        _ = &mut deadline => break,
                        command = commands.recv() => match command {
                            None => return,
                            Some(Command::Request { reply, .. }) => { let _ = reply.send(Err(ClientError::NotConnected)); }
                            Some(Command::Subscribe(_)) => {}
                        },
                    }
                }
                if !unreachable {
                    backoff = (backoff * 2).min(MAX_BACKOFF);
                }
            }
        }
    }
}

fn lost(reason: impl Into<String>, was_ready: bool) -> SessionEnd {
    SessionEnd::Lost {
        reason: reason.into(),
        was_ready,
        unreachable: false,
    }
}

fn unreachable(reason: impl Into<String>) -> SessionEnd {
    SessionEnd::Lost {
        reason: reason.into(),
        was_ready: false,
        unreachable: true,
    }
}

async fn session(
    target: &DaemonTarget,
    channel: Channel,
    client_id: &str,
    instance_id: &str,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    events: &fmpsc::UnboundedSender<ClientEvent>,
) -> SessionEnd {
    let (mut sender, mut receiver) = match platform::connect(target, channel.path()).await {
        Ok(socket) => socket,
        Err(ConnectError::Unreachable(reason)) => return unreachable(reason),
        Err(ConnectError::Failed(reason)) => return lost(reason, false),
    };

    let source = client_peer(client_id, instance_id);
    let mut capabilities: Vec<String> = ["encoding.json", "event.notify", "stream.subscription.v1"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    capabilities.extend(
        nerve_contracts::OPERATION_METHODS
            .iter()
            .map(|m| format!("operation.{m}")),
    );
    let hello = envelope(
        &message_id(),
        "hello",
        &source,
        &json!({ "role": "workbench_server" }),
        json!({
            "requestedVersion": 1,
            "capabilities": capabilities,
            "requiredCapabilities": ["encoding.json", "event.notify", "stream.subscription.v1"],
            "encodings": ["json"],
        }),
    );
    if let Err(e) = sender.send(hello).await {
        return lost(e, false);
    }

    // Handshake: wait for `welcome`.
    let handshake = async {
        loop {
            let text = receiver.next().await?;
            let message = decode(&text).map_err(|e| e.to_string())?;
            match message.kind.as_str() {
                "welcome" => {
                    return serde_json::from_value(message.data).map_err(|e| e.to_string());
                }
                "error" => {
                    let error: ErrorData =
                        serde_json::from_value(message.data).map_err(|e| e.to_string())?;
                    return Err(format!("handshake refused: {}", error.message));
                }
                _ => {}
            }
        }
    };
    let welcome: Result<WelcomeData, String> = tokio::select! {
        welcome = handshake => welcome,
        _ = platform::sleep(HANDSHAKE_TIMEOUT) => Err("handshake timed out".into()),
    };
    let welcome = match welcome {
        Ok(welcome) => welcome,
        Err(reason) => return lost(reason, false),
    };

    let target_peer = peer_json(&welcome.accepting_peer);
    let session_id = welcome.session_id.clone();
    let send = |kind: &str, data: Value| envelope(&message_id(), kind, &source, &target_peer, data);
    if let Err(e) = sender
        .send(send("ready", json!({ "sessionId": session_id })))
        .await
    {
        return lost(e, false);
    }
    let _ = events.unbounded_send(ClientEvent::Connected {
        session_id: session_id.clone(),
    });

    let heartbeat_interval = Duration::from_millis(welcome.heartbeat.interval_ms.get());
    let heartbeat_timeout = Duration::from_millis(welcome.heartbeat.timeout_ms.get());
    // How often heartbeats and request deadlines are checked.
    let check_interval = heartbeat_interval
        .min(Duration::from_secs(5))
        .max(Duration::from_secs(1));
    let mut check = pin!(platform::sleep(check_interval));
    let mut last_heartbeat_sent = Instant::now();
    let mut last_seen = Instant::now();
    let mut pending: Pending = HashMap::new();
    let fail_pending = |pending: &mut Pending| {
        for (_, (_, _, reply)) in pending.drain() {
            let _ = reply.send(Err(ClientError::Disconnected));
        }
    };

    loop {
        tokio::select! {
            frame = receiver.next() => {
                let text = match frame {
                    Ok(text) => text,
                    Err(reason) => {
                        fail_pending(&mut pending);
                        return lost(reason, true);
                    }
                };
                last_seen = Instant::now();
                let message = match decode(&text) {
                    Ok(message) => message,
                    Err(e) => {
                        log::error!("nerve-client: undecodable frame: {e}");
                        continue;
                    }
                };
                let correlation = message.reply_to.clone().or(message.correlation_id.clone());
                match message.kind.as_str() {
                    "response" => {
                        let Some((method, _, reply)) = correlation.and_then(|id| pending.remove(&id)) else { continue };
                        let result = match serde_json::from_value::<ResponseData>(message.data) {
                            Ok(data) if data.ok => Ok(data.result),
                            Ok(_) => Err(ClientError::Protocol { code: "NOT_OK".into(), message: format!("{method} failed"), details: Default::default() }),
                            Err(e) => Err(ClientError::Decode(e.to_string())),
                        };
                        let _ = reply.send(result);
                    }
                    "error" => {
                        let error: Option<ErrorData> = serde_json::from_value(message.data).ok();
                        let (code, text, close) = match &error {
                            Some(e) => (format!("{:?}", e.code), e.message.clone(), e.close.unwrap_or(false)),
                            None => ("UNKNOWN".to_string(), "protocol error".to_string(), false),
                        };
                        if let Some((_, _, reply)) = correlation.and_then(|id| pending.remove(&id)) {
                            let _ = reply.send(Err(ClientError::Protocol { code: code.clone(), message: text.clone(), details: error.map(|e| e.details).unwrap_or_default() }));
                        } else {
                            log::error!("nerve-client: {code}: {text}");
                        }
                        if close {
                            fail_pending(&mut pending);
                            return lost(format!("{code}: {text}"), true);
                        }
                    }
                    "event.batch" => match serde_json::from_value::<EventBatchData>(message.data) {
                        Ok(batch) => {
                            let events_out = batch
                                .events
                                .into_iter()
                                .map(|e| StreamEvent { seq: e.seq.get(), event_type: e.type_, data: e.data })
                                .collect();
                            let _ = events.unbounded_send(ClientEvent::StreamEvents { stream: batch.stream, events: events_out });
                        }
                        Err(e) => log::error!("nerve-client: bad event.batch: {e}"),
                    },
                    "event.notify" => match serde_json::from_value::<EventNotifyData>(message.data) {
                        Ok(notify) => {
                            for event in notify.events {
                                let _ = events.unbounded_send(ClientEvent::Notice { event_type: event.type_, data: event.data });
                            }
                        }
                        Err(e) => log::error!("nerve-client: bad event.notify: {e}"),
                    },
                    "stream.subscription.updated" => {
                        if let Ok(updated) = serde_json::from_value::<SubscriptionUpdatedData>(message.data) {
                            let _ = events.unbounded_send(ClientEvent::SubscriptionUpdated(updated));
                        }
                    }
                    "goodbye" => {
                        let reason = serde_json::from_value::<GoodbyeData>(message.data)
                            .map(|g| format!("daemon said goodbye: {:?}", g.reason))
                            .unwrap_or_else(|_| "daemon said goodbye".into());
                        fail_pending(&mut pending);
                        return lost(reason, true);
                    }
                    _ => {}
                }
            }
            command = commands.recv() => match command {
                None => {
                    let goodbye = send("goodbye", json!({ "sessionId": session_id, "reason": "client_closing" }));
                    let _ = sender.send(goodbye).await;
                    sender.close().await;
                    return SessionEnd::Shutdown;
                }
                Some(Command::Request { method, params, reply }) => {
                    let id = message_id();
                    let mut body = json!({ "method": method, "timeoutMs": REQUEST_TIMEOUT.as_millis() as u64 });
                    // An operation without params is refused when it gets null.
                    if !params.is_null() {
                        body["params"] = params;
                    }
                    let frame = envelope(&id, "request", &source, &target_peer, body);
                    if let Err(e) = sender.send(frame).await {
                        let _ = reply.send(Err(ClientError::Disconnected));
                        fail_pending(&mut pending);
                        return lost(e, true);
                    }
                    pending.insert(id, (method, Instant::now() + REQUEST_TIMEOUT, reply));
                }
                Some(Command::Subscribe(cursors)) => {
                    let streams: Vec<Value> = cursors
                        .iter()
                        .map(|c| json!({ "stream": c.stream, "processedSeq": c.processed_seq }))
                        .collect();
                    let frame = send(
                        "stream.subscription.set",
                        json!({ "sessionId": session_id, "subscriptionId": crate::create_id("sub"), "streams": streams }),
                    );
                    if let Err(e) = sender.send(frame).await {
                        fail_pending(&mut pending);
                        return lost(e, true);
                    }
                }
            },
            _ = &mut check => {
                check.set(platform::sleep(check_interval));
                let now_instant = Instant::now();
                if now_instant.duration_since(last_seen) > heartbeat_timeout {
                    fail_pending(&mut pending);
                    return lost("heartbeat timed out", true);
                }
                if now_instant.duration_since(last_heartbeat_sent) >= heartbeat_interval {
                    last_heartbeat_sent = now_instant;
                    let frame = send("heartbeat", json!({ "sessionId": session_id, "sentAt": now() }));
                    if let Err(e) = sender.send(frame).await {
                        fail_pending(&mut pending);
                        return lost(e, true);
                    }
                }
                let expired: Vec<String> = pending
                    .iter()
                    .filter(|(_, (_, deadline, _))| *deadline <= now_instant)
                    .map(|(id, _)| id.clone())
                    .collect();
                for id in expired {
                    if let Some((_, _, reply)) = pending.remove(&id) {
                        let _ = reply.send(Err(ClientError::Timeout));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/connection.rs"]
mod tests;
