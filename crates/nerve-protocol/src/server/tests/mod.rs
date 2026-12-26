use std::sync::Arc;
use std::time::Duration;

use futures::channel::mpsc::{self, UnboundedReceiver, UnboundedSender};
use nerve_contracts::{ApiError, NerveMessage, NotifyEvent, PeerDescriptor, PeerRole, operations};
use serde_json::{Value, json};
use tokio::sync::Notify;

use super::*;
use crate::dispatch::Operations;
use crate::fakes::MemoryStreams;
use crate::ports::Register;
use crate::{codec, envelope};

fn projects() -> nerve_contracts::ProjectListResult {
    serde_json::from_value(json!([])).unwrap()
}

fn deleted() -> nerve_contracts::ConversationDeleteResult {
    serde_json::from_value(Value::Null).unwrap()
}

struct Client {
    to_server: UnboundedSender<String>,
    from_server: UnboundedReceiver<Outbound>,
    session: SessionSender,
    peer: PeerDescriptor,
    server: PeerDescriptor,
    session_id: String,
}

fn ui() -> PeerDescriptor {
    PeerDescriptor {
        role: PeerRole::Ui,
        id: Some("ui_1".into()),
        name: None,
        instance_id: None,
    }
}

fn open(config: impl FnOnce(SessionConfig) -> SessionConfig, operations: Operations) -> Client {
    open_channel(Channel::Conversations, config, operations)
}

fn open_channel(
    channel: Channel,
    config: impl FnOnce(SessionConfig) -> SessionConfig,
    operations: Operations,
) -> Client {
    let server = SessionConfig::server_peer("daemon_1");
    let dispatcher = Dispatcher::new(Arc::new(operations), channel);
    let (to_server, inbound) = mpsc::unbounded();
    let (outbound, from_server) = mpsc::unbounded();
    let config = config(SessionConfig::new(server.clone(), dispatcher));
    let session = ProtocolServerSession::run(inbound, outbound, config);
    Client {
        to_server,
        from_server,
        session,
        peer: ui(),
        server,
        session_id: String::new(),
    }
}

impl Client {
    fn send(&self, kind: &str, data: Value) -> String {
        let message = envelope::message(kind, &data, &self.peer, &self.server);
        let frame = codec::encode(&message, usize::MAX).unwrap();
        self.to_server.unbounded_send(frame).unwrap();
        message.id
    }

    async fn frame(&mut self) -> Outbound {
        futures::StreamExt::next(&mut self.from_server)
            .await
            .expect("the session closed its sink")
    }

    async fn message(&mut self) -> NerveMessage {
        match self.frame().await {
            Outbound::Text(text) => codec::decode(&text, usize::MAX).unwrap(),
            close @ Outbound::Close { .. } => panic!("unexpected {close:?}"),
        }
    }

    async fn expect(&mut self, kind: &str) -> NerveMessage {
        let message = self.message().await;
        assert_eq!(message.kind, kind, "{}", message.data);
        message
    }

    async fn handshake(&mut self) {
        let capabilities = self.session_capabilities();
        self.send(
            "hello",
            json!({
                "requestedVersion": 1,
                "capabilities": capabilities,
                "requiredCapabilities": ["stream.subscription.v1"],
                "encodings": ["json"],
            }),
        );
        let welcome = self.expect("welcome").await;
        self.session_id = welcome.data["sessionId"].as_str().unwrap().into();
        self.send("ready", json!({ "sessionId": self.session_id }));
    }

    fn session_capabilities(&self) -> Vec<String> {
        let mut all = Channel::Conversations.capabilities();
        all.extend(Channel::Workbench.capabilities());
        all
    }

    fn request(&self, method: &str, params: Value) -> String {
        self.send("request", json!({ "method": method, "params": params }))
    }

    fn subscribe(&self, streams: Value) -> String {
        self.send(
            "stream.subscription.set",
            json!({ "sessionId": self.session_id, "subscriptionId": "sub_1", "streams": streams }),
        )
    }

    fn notice(&self, event_type: &str, data: Value) {
        self.session.notify(NotifyEvent {
            id: "evt_1".into(),
            ts: "2026-01-01T00:00:00.000Z".into(),
            type_: event_type.into(),
            data,
        });
    }
}

#[tokio::test]
async fn answers_a_request_and_refuses_bad_ones() {
    let mut operations = Operations::new();
    operations
        .handle::<operations::ProjectList, _, _>(|ctx, _| async move {
            assert_eq!(ctx.peer.unwrap().id.as_deref(), Some("ui_1"));
            Ok(projects())
        })
        .unwrap();
    operations
        .handle::<operations::ConversationDelete, _, _>(|_, _| async {
            Err(ApiError::new(404, "CONVERSATION_NOT_FOUND", "gone"))
        })
        .unwrap();
    let mut client = open(|config| config, operations);
    client.handshake().await;

    let id = client.request("project.list", json!({}));
    let response = client.expect("response").await;
    assert_eq!(response.reply_to, Some(id));
    assert_eq!(response.data["method"], "project.list");

    client.request("conversation.delete", json!({}));
    let error = client.expect("error").await;
    assert_eq!(error.data["code"], "DOMAIN_VALIDATION_FAILED");
    assert_eq!(
        error.data["message"],
        "Invalid parameters for conversation.delete"
    );

    // The conversations channel reports domain refusals as internal errors.
    client.request("conversation.delete", json!({ "conversationId": "conv_1" }));
    let error = client.expect("error").await;
    assert_eq!(error.data["code"], "INTERNAL_ERROR");
    assert_eq!(error.data["message"], "gone");

    client.request("project.get", json!({ "projectId": "proj_1" }));
    assert_eq!(
        client.expect("error").await.data["code"],
        "METHOD_NOT_FOUND"
    );
}

#[tokio::test]
async fn a_mutation_holds_later_requests_but_not_notices() {
    let release = Arc::new(Notify::new());
    let mut operations = Operations::new();
    let gate = release.clone();
    operations
        .handle::<operations::ConversationDelete, _, _>(move |_, _| {
            let gate = gate.clone();
            async move {
                gate.notified().await;
                Ok(deleted())
            }
        })
        .unwrap();
    operations
        .handle::<operations::ProjectList, _, _>(|_, _| async { Ok(projects()) })
        .unwrap();
    let mut client = open(|config| config, operations);
    client.handshake().await;

    let delete = client.request("conversation.delete", json!({ "conversationId": "conv_1" }));
    let list = client.request("project.list", json!({}));
    client.notice(
        "conversation.deleted",
        json!({ "projectId": "proj_1", "conversationId": "conv_1" }),
    );
    client.expect("event.notify").await;
    release.notify_one();
    assert_eq!(client.expect("response").await.reply_to, Some(delete));
    assert_eq!(client.expect("response").await.reply_to, Some(list));
}

#[tokio::test]
async fn replays_then_sends_live_events_once() {
    let streams = Arc::new(MemoryStreams::default());
    streams.append("conv/a", "conversation.event", json!({ "n": 1 }));
    let second = streams.append("conv/a", "conversation.event", json!({ "n": 2 }));
    let source = streams.clone();
    let mut client = open(
        move |mut config| {
            config.streams = Some(source);
            config
        },
        Operations::new(),
    );
    client.handshake().await;

    let set = client.subscribe(json!([
        { "stream": "conv/a", "processedSeq": 0 },
        { "stream": "conv/missing", "processedSeq": 0 },
    ]));
    let updated = client.expect("stream.subscription.updated").await;
    assert_eq!(updated.correlation_id, Some(set));
    assert_eq!(updated.data["streams"][0]["mode"], "replay");
    assert_eq!(updated.data["streams"][1]["mode"], "unavailable");
    let replay = client.expect("event.batch").await;
    assert_eq!(replay.data["reason"], "replay");
    assert_eq!(replay.data["lastSeq"], 2);

    // An event already replayed is not sent again.
    client.session.publish("conv/a", second);
    let third = streams.append("conv/a", "conversation.event", json!({ "n": 3 }));
    client.session.publish("conv/a", third);
    let live = client.expect("event.batch").await;
    assert_eq!(live.data["reason"], "live");
    assert_eq!(live.data["firstSeq"], 3);
    assert!(client.session.is_stream_active("conv/a"));
}

#[tokio::test]
async fn a_cursor_ahead_needs_a_snapshot_and_workbench_has_no_streams() {
    let streams = Arc::new(MemoryStreams::default());
    streams.create("conv/a");
    let mut client = open(
        move |mut config| {
            config.streams = Some(streams);
            config
        },
        Operations::new(),
    );
    client.handshake().await;
    client.subscribe(json!([{ "stream": "conv/a", "processedSeq": 5 }]));
    let updated = client.expect("stream.subscription.updated").await;
    assert_eq!(updated.data["streams"][0]["mode"], "snapshot_required");

    let mut workbench = open_channel(Channel::Workbench, |config| config, Operations::new());
    workbench.handshake().await;
    workbench.subscribe(json!([]));
    assert_eq!(
        workbench.expect("error").await.data["code"],
        "CAPABILITY_REQUIRED"
    );
}

#[tokio::test(start_paused = true)]
async fn beats_and_gives_up_on_a_silent_client() {
    let mut client = open(|config| config, Operations::new());
    client.handshake().await;
    client.expect("heartbeat").await;
    client.expect("heartbeat").await;
    let mut message = client.expect("heartbeat").await;
    if message.kind == "heartbeat" {
        message = client.message().await;
    }
    assert_eq!(message.data["reason"], "idle_timeout");
}

#[tokio::test]
async fn says_goodbye_on_shutdown_and_closes_on_bad_frames() {
    let mut client = open(|config| config, Operations::new());
    client.handshake().await;
    // The handshake is processed before the shutdown.
    client.subscribe(json!([]));
    client.expect("error").await;
    client.session.shutdown("Daemon shutting down").await;
    assert_eq!(
        client.expect("goodbye").await.data["reason"],
        "server_shutdown"
    );
    assert_eq!(
        client.frame().await,
        Outbound::Close {
            code: 1001,
            reason: "Daemon shutting down".into()
        }
    );

    let mut client = open(|config| config, Operations::new());
    client.to_server.unbounded_send("nope".into()).unwrap();
    assert_eq!(
        client.frame().await,
        Outbound::Close {
            code: 1002,
            reason: "protocol_error".into()
        }
    );
    tokio::time::timeout(Duration::from_secs(5), client.session.closed())
        .await
        .unwrap();
}

/// `server-shutdown.test.ts`: one goodbye, then the close; a second shutdown
/// sends nothing.
#[tokio::test]
async fn shutdown_says_goodbye_once() {
    let mut client = open(|config| config, Operations::new());
    client.handshake().await;
    let session = client.session.clone();
    tokio::join!(session.shutdown("stop"), session.shutdown("stop"));
    let goodbye = client.expect("goodbye").await;
    assert_eq!(goodbye.data["reason"], "server_shutdown");
    assert!(matches!(
        client.frame().await,
        Outbound::Close { code: 1001, .. }
    ));
}

#[tokio::test]
async fn a_notice_with_a_secret_is_not_sent() {
    let mut client = open(|config| config, Operations::new());
    client.handshake().await;
    client.notice(
        "scratchNote.changed",
        json!({ "projectId": "p", "token": "t" }),
    );
    client.notice("scratchNote.changed", json!({ "projectId": "p2" }));
    let sent = client.expect("event.notify").await.data;
    assert_eq!(sent["events"].as_array().map(Vec::len), Some(1));
    assert_eq!(sent["events"][0]["data"]["projectId"], "p2");
}
