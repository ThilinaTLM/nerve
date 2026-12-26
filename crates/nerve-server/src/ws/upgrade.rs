//! The upgrade: the access gate, then a protocol session over the socket.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Extension;
use axum::Router;
use axum::extract::ws::{CloseFrame, Message as Frame, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use futures::{SinkExt, StreamExt, future, stream};
use nerve_core::Engine;
use nerve_protocol::dispatch::{Channel, Dispatcher, Operations};
use nerve_protocol::ids::dashed_id;
use nerve_protocol::server::{Outbound, ProtocolServerSession, SessionConfig};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use super::conversation::{self, Bounds, Message, Streams};
use super::demand::Demand;
use super::hub::Hub;
use crate::access::gate::GateRequest;
use crate::access::sockets::{REVOKED_CLOSE_CODE, Tracked};
use crate::diagnostics::performance::COLLECTOR;
use crate::http::auth::ApiGate;
use crate::http::client::ClientInfo;
use crate::http::host::is_loopback_address;
use crate::http::listener::ConnectionStop;

#[derive(Clone)]
pub struct Channels {
    pub gate: ApiGate,
    pub hub: Arc<Hub>,
    pub engine: Engine,
    pub operations: Arc<Operations>,
    pub daemon_id: String,
    pub cancel: CancellationToken,
}

#[derive(serde::Deserialize)]
struct Ticket {
    ticket: Option<String>,
}

pub fn router(channels: Channels) -> Router {
    // The same operations without a session.
    let http = crate::http::routes::protocol::router(
        channels.operations.clone(),
        channels.daemon_id.clone(),
        channels.cancel.clone(),
    );
    Router::new()
        .route("/ws/workbench", get(workbench))
        .route("/ws/conversations", get(conversations))
        .with_state(channels)
        .merge(http)
}

macro_rules! upgrade {
    ($name:ident, $channel:expr) => {
        async fn $name(
            State(channels): State<Channels>,
            Extension(client): Extension<ClientInfo>,
            Query(query): Query<Ticket>,
            ends: Option<Extension<ConnectionStop>>,
            headers: HeaderMap,
            upgrade: WebSocketUpgrade,
        ) -> Response {
            let tracked = match admit(&channels, &client, &headers, query.ticket).await {
                Ok(tracked) => tracked,
                Err(refusal) => return refusal,
            };
            let cancel = ends.map_or_else(|| channels.cancel.clone(), |ends| ends.0.0);
            upgrade.on_upgrade(move |socket| run(channels, $channel, socket, cancel, tracked))
        }
    };
}
upgrade!(workbench, Channel::Workbench);
upgrade!(conversations, Channel::Conversations);

/// The statuses clients read; a refused upgrade has no body. An admitted socket is
/// tracked at once, so that revoking its credential closes it.
async fn admit(
    channels: &Channels,
    client: &ClientInfo,
    headers: &HeaderMap,
    ticket: Option<String>,
) -> Result<Option<Tracked>, Response> {
    let gate = match &channels.gate {
        ApiGate::Gate(gate) => gate,
        ApiGate::LoopbackOnly if is_loopback_address(&client.ip) => return Ok(None),
        ApiGate::LoopbackOnly => return Err(StatusCode::UNAUTHORIZED.into_response()),
    };
    let request = GateRequest {
        method: &Method::GET,
        headers,
        client,
        websocket: true,
        ticket: ticket.as_deref(),
    };
    match gate.authenticate(request, false).await {
        Ok(admitted) => Ok(admitted
            .principal
            .and_then(|principal| gate.track(&principal))),
        Err(error) => {
            let mut response = error.into_response();
            *response.body_mut() = axum::body::Body::empty();
            Err(response)
        }
    }
}

async fn run(
    channels: Channels,
    channel: Channel,
    socket: WebSocket,
    cancel: CancellationToken,
    tracked: Option<Tracked>,
) {
    let (sink, stream) = socket.split();
    let demand = Arc::new(Demand::default());
    let asked = demand.clone();
    let inbound = stream
        .take_while(|frame| future::ready(frame.is_ok()))
        .filter_map(|frame| {
            future::ready(match frame {
                Ok(Frame::Text(text)) => Some(text.as_str().to_owned()),
                // The reference reads a binary frame as UTF-8 text.
                Ok(Frame::Binary(bytes)) => Some(String::from_utf8_lossy(&bytes).into_owned()),
                _ => None,
            })
        })
        .inspect(move |frame: &String| asked.receive(frame));
    // Nothing is read, so no welcome is sent, before the hub knows the session:
    // what changes after the welcome must reach it.
    let (registered, registration) = oneshot::channel::<()>();
    let inbound = stream::once(registration)
        .filter_map(|_| future::ready(None::<String>))
        .chain(inbound);
    let outbound = sink.with(|frame| {
        future::ready(Ok::<_, axum::Error>(match frame {
            Outbound::Text(text) => Frame::Text(text.into()),
            Outbound::Close { code, reason } => Frame::Close(Some(CloseFrame {
                code,
                reason: reason.into(),
            })),
        }))
    });

    let _counted = Counted::new();
    let owner = dashed_id("conn");
    let dispatcher = Dispatcher::new(channels.operations.clone(), channel);
    let mut config = SessionConfig::new(
        SessionConfig::server_peer(channels.daemon_id.clone()),
        dispatcher,
    );
    config.monitor_owner = Some(owner.clone());
    config.cancel = cancel;
    let delivery = match channel {
        Channel::Workbench => None,
        Channel::Conversations => {
            let bounds = Bounds::default();
            let (messages, queue) = mpsc::unbounded_channel();
            config.streams = Some(Arc::new(Streams {
                engine: channels.engine.clone(),
                bounds: bounds.clone(),
                watch: messages.clone(),
            }));
            let catch_up = messages.clone();
            config.on_activated = Some(Box::new(move |streams: &[String]| {
                let _ = catch_up.send(Message::CatchUp(streams.to_vec()));
            }));
            Some((messages, queue, bounds))
        }
    };
    let hub = channels.hub.clone();
    let closing = owner.clone();
    config.on_closed = Some(Box::new(move || hub.remove(&closing)));
    let session = ProtocolServerSession::run(Box::pin(inbound), Box::pin(outbound), config);
    match delivery {
        None => channels.hub.add(&owner, session.clone(), None, demand),
        Some((messages, queue, bounds)) => {
            channels
                .hub
                .add(&owner, session.clone(), Some(messages), demand);
            tokio::spawn(conversation::deliver(
                channels.engine.clone(),
                channels.hub.clone(),
                session.clone(),
                bounds,
                queue,
            ));
        }
    }
    let _ = registered.send(());
    let Some(tracked) = tracked else {
        return session.closed().await;
    };
    tokio::select! {
        () = session.closed() => {}
        () = tracked.revoked.cancelled() => {
            session.close(REVOKED_CLOSE_CODE, "Credential revoked");
            session.closed().await;
        }
    }
}

/// Counts the sessions while performance diagnostics are on.
struct Counted;

static SESSIONS: AtomicUsize = AtomicUsize::new(0);

impl Counted {
    fn new() -> Self {
        let open = SESSIONS.fetch_add(1, Ordering::AcqRel) + 1;
        COLLECTOR.count("websocket.sessionOpened", 1.0, None);
        COLLECTOR.gauge("websocket.sessions", open as f64);
        Counted
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        let open = SESSIONS.fetch_sub(1, Ordering::AcqRel) - 1;
        COLLECTOR.count("websocket.sessionClosed", 1.0, None);
        COLLECTOR.gauge("websocket.sessions", open as f64);
    }
}
