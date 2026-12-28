//! The connection actor: connect, handshake, heartbeat, RPC correlation,
//! stream delivery and reconnect with backoff. The same on every platform;
//! the socket, timers and where the actor runs come from `native.rs` or
//! `web.rs`.

use std::pin::pin;
use std::time::Duration;

use futures::channel::{mpsc as fmpsc, oneshot};
use nerve_contracts::{Operation, PeerDescriptor, PeerRole, SubscriptionUpdatedData, WelcomeData};
use nerve_protocol::client::{ClientSession, HANDSHAKE_TIMEOUT, Incoming, hello, read_welcome};
use serde_json::Value;
use tokio::sync::mpsc;
use web_time::Instant;

use crate::discovery::DaemonTarget;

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
    /// The remote daemon refused this device's credential. The connection has
    /// ended and does not retry.
    SignedOut {
        reason: String,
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
        reply: Reply,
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

    /// A client whose calls `answer` replies to, given the method and its
    /// params; `None` fails the call as [`ClientError::NotConnected`]. For
    /// showing real views with made-up data.
    pub fn scripted(
        answer: impl Fn(&'static str, &Value) -> Option<Value> + Send + 'static,
    ) -> Client {
        let (commands, mut requests) = mpsc::unbounded_channel();
        platform::spawn("nerve-client-scripted".into(), move || async move {
            while let Some(command) = requests.recv().await {
                if let Command::Request {
                    method,
                    params,
                    reply,
                } = command
                {
                    reply(answer(method, &params).ok_or(ClientError::NotConnected));
                }
            }
        });
        Client { commands }
    }

    /// Calls an operation and decodes its typed result.
    pub async fn request<O: Operation>(
        &self,
        params: &O::Params,
    ) -> Result<O::Result, ClientError> {
        let params =
            serde_json::to_value(params).map_err(|e| ClientError::Decode(e.to_string()))?;
        self.send::<O, _>(params, |value| {
            serde_path_to_error::deserialize(value).map_err(|e| {
                ClientError::Decode(format!("{} at {}: {}", O::METHOD, e.path(), e.inner()))
            })
        })
        .await
    }

    /// Calls an operation with JSON params and result. For sparse documents
    /// edited by JSON pointer (agent settings), where the typed form adds nothing.
    pub async fn request_json<O: Operation>(&self, params: Value) -> Result<Value, ClientError> {
        self.send::<O, _>(params, Ok).await
    }

    /// `decode` runs on the connection's thread: a page of history takes
    /// milliseconds, which the caller's thread (the UI) cannot spare.
    async fn send<O: Operation, T: Send + 'static>(
        &self,
        params: Value,
        decode: impl FnOnce(Value) -> Result<T, ClientError> + Send + 'static,
    ) -> Result<T, ClientError> {
        let (reply, rx) = oneshot::channel();
        self.commands
            .send(Command::Request {
                method: O::METHOD,
                params,
                reply: Box::new(move |result| {
                    let _ = reply.send(result.and_then(decode));
                }),
            })
            .map_err(|_| ClientError::NotConnected)?;
        rx.await.map_err(|_| ClientError::Disconnected)?
    }

    /// Replaces the set of subscribed streams (the server's model is a full set).
    pub fn subscribe(&self, cursors: Vec<StreamCursor>) {
        let _ = self.commands.send(Command::Subscribe(cursors));
    }
}

/// Takes the answer of a request. Dropped without one, the request fails as
/// disconnected.
type Reply = Box<dyn FnOnce(Result<Value, ClientError>) + Send>;
/// A session whose requests carry where their answer goes.
type Session = ClientSession<Reply>;

enum ConnectError {
    /// The daemon is not up (yet): retry at [`UNREACHABLE_POLL`].
    Unreachable(String),
    Failed(String),
    /// A remote daemon refused the credential: do not retry. A browser
    /// reloads to its sign-in page instead.
    #[cfg_attr(target_family = "wasm", expect(dead_code))]
    SignedOut(String),
}

enum SessionEnd {
    /// Every client handle was dropped.
    Shutdown,
    /// [`ConnectError::SignedOut`].
    SignedOut(String),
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
            // Dropping `commands` fails later requests as not connected.
            SessionEnd::SignedOut(reason) => {
                tracing::warn!("{reason}");
                let _ = events.unbounded_send(ClientEvent::SignedOut { reason });
                return;
            }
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
                    tracing::warn!("{reason}; retrying in {delay:?}");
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
                            Some(Command::Request { reply, .. }) => { reply(Err(ClientError::NotConnected)); }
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
        Err(ConnectError::SignedOut(reason)) => return SessionEnd::SignedOut(reason),
    };

    let source = PeerDescriptor {
        role: PeerRole::Ui,
        id: Some(client_id.to_owned()),
        name: Some("Nerve Native".to_owned()),
        instance_id: Some(instance_id.to_owned()),
    };
    if let Err(e) = sender.send(hello(&source)).await {
        return lost(e, false);
    }

    // Handshake: wait for `welcome`.
    let handshake = async {
        loop {
            let text = receiver.next().await?;
            if let Some(welcome) = read_welcome(&text)? {
                return Ok(welcome);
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

    let (mut session, ready) = Session::open(source, welcome, Instant::now());
    if let Err(e) = sender.send(ready).await {
        return lost(e, false);
    }
    let _ = events.unbounded_send(ClientEvent::Connected {
        session_id: session.session_id().to_owned(),
    });

    let check_interval = session.check_interval();
    let mut check = pin!(platform::sleep(check_interval));
    let fail_pending = |session: &mut Session| {
        for reply in session.drain() {
            reply(Err(ClientError::Disconnected));
        }
    };

    loop {
        tokio::select! {
            frame = receiver.next() => {
                let text = match frame {
                    Ok(text) => text,
                    Err(reason) => {
                        fail_pending(&mut session);
                        return lost(reason, true);
                    }
                };
                let Some(incoming) = session.receive(&text, Instant::now()) else {
                    continue;
                };
                if let Some(reason) = deliver(incoming, events) {
                    fail_pending(&mut session);
                    return lost(reason, true);
                }
            }
            command = commands.recv() => match command {
                None => {
                    let _ = sender.send(session.goodbye()).await;
                    sender.close().await;
                    return SessionEnd::Shutdown;
                }
                Some(Command::Request { method, params, reply }) => {
                    let frame = session.request(method, params, reply, Instant::now());
                    if let Err(e) = sender.send(frame).await {
                        fail_pending(&mut session);
                        return lost(e, true);
                    }
                }
                Some(Command::Subscribe(cursors)) => {
                    let frame = session.subscribe(
                        cursors.iter().map(|c| (c.stream.as_str(), c.processed_seq)),
                    );
                    if let Err(e) = sender.send(frame).await {
                        fail_pending(&mut session);
                        return lost(e, true);
                    }
                }
            },
            _ = &mut check => {
                check.set(platform::sleep(check_interval));
                let tick = session.tick(Instant::now());
                if tick.lost {
                    fail_pending(&mut session);
                    return lost("heartbeat timed out", true);
                }
                if let Some(frame) = tick.heartbeat
                    && let Err(e) = sender.send(frame).await
                {
                    fail_pending(&mut session);
                    return lost(e, true);
                }
                for reply in tick.expired {
                    reply(Err(ClientError::Timeout));
                }
            }
        }
    }
}

/// Answers requests and reports events. Returns why the session is over, if the
/// frame ended it.
fn deliver(
    incoming: Incoming<Reply>,
    events: &fmpsc::UnboundedSender<ClientEvent>,
) -> Option<String> {
    let report = |event| {
        let _ = events.unbounded_send(event);
    };
    match incoming {
        Incoming::Response { tag, result } => {
            tag(result.map_err(ClientError::Decode));
        }
        Incoming::Refused { tag, error, lost } => {
            let (code, message) = match &error {
                Some(e) => (format!("{:?}", e.code), e.message.clone()),
                None => ("UNKNOWN".to_string(), "protocol error".to_string()),
            };
            match tag {
                Some(reply) => {
                    reply(Err(ClientError::Protocol {
                        code,
                        message,
                        details: error
                            .and_then(|e| e.details)
                            .map(|d| d.into_iter().collect())
                            .unwrap_or_default(),
                    }));
                }
                None => tracing::error!("{code}: {message}"),
            }
            return lost;
        }
        Incoming::Events(batch) => report(ClientEvent::StreamEvents {
            stream: batch.stream,
            events: batch
                .events
                .into_iter()
                .map(|e| StreamEvent {
                    seq: e.seq,
                    event_type: e.type_,
                    data: e.data,
                })
                .collect(),
        }),
        Incoming::Notices(notify) => {
            for event in notify.events {
                report(ClientEvent::Notice {
                    event_type: event.type_,
                    data: event.data,
                });
            }
        }
        Incoming::Subscribed(updated) => report(ClientEvent::SubscriptionUpdated(updated)),
        Incoming::Goodbye(reason) => return Some(reason),
        Incoming::Unreadable(problem) => tracing::error!("{problem}"),
    }
    None
}

#[cfg(test)]
#[path = "tests/connection.rs"]
mod tests;
