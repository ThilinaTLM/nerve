//! The server side of one connection. The caller turns its socket into a
//! stream of text frames and a sink of [`Outbound`], and keeps the
//! [`SessionSender`] to publish events and notices or to close.

mod session;
mod writer;

use std::collections::HashSet;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures::{Sink, Stream};
use nerve_contracts::{
    ApiError, EventEnvelope, NerveMessage, NotifyEvent, PeerDescriptor, PeerRole, ProtocolLimits,
};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::dispatch::{Channel, Dispatcher};
use crate::ports::StreamSource;

/// What the server writes to the socket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outbound {
    Text(String),
    Close { code: u16, reason: String },
}

#[derive(Clone, Copy, Debug)]
pub struct Heartbeat {
    pub interval: Duration,
    /// Silence after which the client is given up, also during the handshake.
    pub timeout: Duration,
}

impl Default for Heartbeat {
    fn default() -> Self {
        Self {
            interval: Duration::from_secs(30),
            timeout: Duration::from_secs(70),
        }
    }
}

/// The limits the server announces.
pub fn default_limits() -> ProtocolLimits {
    ProtocolLimits {
        max_message_bytes: 4 * 1024 * 1024,
        max_batch_events: 500,
        max_batch_bytes: 1024 * 1024,
    }
}

type Observer<T> = Option<Box<dyn Fn(&T) + Send>>;
/// Told which stream was dropped, and why.
pub type StreamUnavailable = Box<dyn Fn(&str, &ApiError) + Send>;

/// How one session behaves. Start from [`SessionConfig::new`].
pub struct SessionConfig {
    pub channel: Channel,
    /// The server, as `welcome.acceptingPeer`.
    pub peer: PeerDescriptor,
    pub capabilities: Vec<String>,
    pub limits: ProtocolLimits,
    pub heartbeat: Heartbeat,
    pub dispatcher: Dispatcher,
    /// `None` on a channel without streams: subscriptions are refused.
    pub streams: Option<Arc<dyn StreamSource>>,
    /// `Ctx::monitor_owner` of this connection's requests.
    pub monitor_owner: Option<String>,
    /// `Ctx::cancel`: the server's shutdown token.
    pub cancel: CancellationToken,
    /// Sees every message of the ready session before it is handled.
    pub on_message: Observer<NerveMessage>,
    /// The subscribed streams, after `stream.subscription.updated` was sent.
    pub on_activated: Observer<[String]>,
    /// A stream was dropped because it could not be read.
    pub on_unavailable: Option<StreamUnavailable>,
    /// The session ended. Release what the connection held.
    pub on_closed: Option<Box<dyn FnOnce() + Send>>,
}

impl SessionConfig {
    pub fn new(peer: PeerDescriptor, dispatcher: Dispatcher) -> Self {
        let channel = dispatcher.channel();
        Self {
            channel,
            peer,
            capabilities: channel.capabilities(),
            limits: default_limits(),
            heartbeat: Heartbeat::default(),
            dispatcher,
            streams: None,
            monitor_owner: None,
            cancel: CancellationToken::new(),
            on_message: None,
            on_activated: None,
            on_unavailable: None,
            on_closed: None,
        }
    }

    /// The peer of a workbench server.
    pub fn server_peer(daemon_id: impl Into<String>) -> PeerDescriptor {
        PeerDescriptor {
            role: PeerRole::WorkbenchServer,
            id: Some(daemon_id.into()),
            name: Some("Nerve Workbench Server".into()),
            instance_id: None,
        }
    }
}

enum Command {
    Publish(String, EventEnvelope),
    Notify(NotifyEvent),
    RemoveStream(String),
    Shutdown(String),
    Close(u16, String),
    Flush(oneshot::Sender<()>),
}

#[derive(Default)]
struct Shared {
    active: Mutex<HashSet<String>>,
    /// Bytes queued for the socket, without replay batches.
    queued: AtomicUsize,
    closed: CancellationToken,
}

impl Shared {
    fn active(&self) -> MutexGuard<'_, HashSet<String>> {
        // The set stays usable after a panic elsewhere.
        self.active.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Talks to a running session. No call blocks or waits for the client.
#[derive(Clone)]
pub struct SessionSender {
    commands: mpsc::UnboundedSender<Command>,
    shared: Arc<Shared>,
}

impl SessionSender {
    fn send(&self, command: Command) {
        // A finished session drops what is sent to it.
        let _ = self.commands.send(command);
    }

    /// A sequenced event; sent only if the client subscribed the stream.
    pub fn publish(&self, stream: impl Into<String>, event: EventEnvelope) {
        self.send(Command::Publish(stream.into(), event));
    }

    /// A notice. Its data must already be validated and, for public events,
    /// guarded.
    pub fn notify(&self, event: NotifyEvent) {
        self.send(Command::Notify(event));
    }

    pub fn remove_stream(&self, stream: impl Into<String>) {
        self.send(Command::RemoveStream(stream.into()));
    }

    pub fn is_stream_active(&self, stream: &str) -> bool {
        self.shared.active().contains(stream)
    }

    /// Says `goodbye server_shutdown`, closes with 1001 and waits for it.
    pub async fn shutdown(&self, message: impl Into<String>) {
        self.send(Command::Shutdown(message.into()));
        self.closed().await;
    }

    /// Closes the socket at once, for a reason outside the protocol.
    pub fn close(&self, code: u16, reason: impl Into<String>) {
        self.send(Command::Close(code, reason.into()));
    }

    /// Waits until everything published so far is queued for the socket.
    pub async fn flush(&self) {
        let (done, wait) = oneshot::channel();
        self.send(Command::Flush(done));
        let _ = wait.await;
    }

    /// Completes when the session ended and its last frame was written.
    pub async fn closed(&self) {
        self.shared.closed.cancelled().await;
    }
}

pub struct ProtocolServerSession;

impl ProtocolServerSession {
    /// Runs a session on its own tasks. It ends when `inbound` ends or the
    /// server closes it. Must be called within a Tokio runtime.
    pub fn run<I, O>(inbound: I, outbound: O, config: SessionConfig) -> SessionSender
    where
        I: Stream<Item = String> + Send + Unpin + 'static,
        O: Sink<Outbound> + Send + Unpin + 'static,
    {
        let (commands, inbox) = mpsc::unbounded_channel();
        let shared = Arc::new(Shared::default());
        let (writer, task) = writer::spawn(outbound, shared.clone());
        tokio::spawn(session::run(
            inbound,
            inbox,
            writer,
            task,
            config,
            shared.clone(),
        ));
        SessionSender { commands, shared }
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
