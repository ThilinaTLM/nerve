use std::time::Duration;

use futures::StreamExt;
use futures::channel::mpsc;
use nerve_contracts::{NerveMessage, PeerDescriptor, PeerRole};
use nerve_core::{Options, RandomIds, SystemClock};
use nerve_protocol::dispatch::{Channel, Dispatcher, Operations};
use nerve_protocol::server::{Outbound, ProtocolServerSession, SessionConfig};
use nerve_protocol::{codec, envelope};
use nerve_storage::db::Db;

use super::*;

struct Empty;

#[async_trait]
impl StreamSource for Empty {
    async fn bounds(&self, _: &str) -> Result<Option<u64>, ApiError> {
        Ok(Some(0))
    }

    async fn read(&self, _: &str, _: u64, _: u64) -> Result<Vec<EventEnvelope>, ApiError> {
        Ok(Vec::new())
    }
}

async fn message(frames: &mut mpsc::UnboundedReceiver<Outbound>) -> NerveMessage {
    let frame = tokio::time::timeout(Duration::from_secs(5), frames.next()).await;
    match frame.expect("no frame").expect("the session closed") {
        Outbound::Text(text) => codec::decode(&text, usize::MAX).unwrap(),
        close @ Outbound::Close { .. } => panic!("unexpected {close:?}"),
    }
}

/// Changes waiting in the delivery queue reach the session together, which
/// keeps only the latest state notice of a scope that it has not written.
#[tokio::test]
async fn every_queue_change_reaches_a_subscriber() {
    let home = tempfile::tempdir().unwrap();
    let engine = Engine::new(Options {
        db: Db::open(
            home.path().join("nerve.sqlite"),
            Arc::new(|error| panic!("{error}")),
        )
        .unwrap(),
        clock: Arc::new(SystemClock),
        ids: Arc::new(RandomIds),
        data_dir: home.path().join("data"),
        inline_files: true,
    });
    let ui = PeerDescriptor {
        role: PeerRole::Ui,
        id: Some("ui_1".into()),
        name: None,
        instance_id: None,
    };
    let server = SessionConfig::server_peer("daemon_1");
    let dispatcher = Dispatcher::new(Arc::new(Operations::new()), Channel::Conversations);
    let mut config = SessionConfig::new(server.clone(), dispatcher);
    config.streams = Some(Arc::new(Empty));
    let (to_server, inbound) = mpsc::unbounded();
    let (outbound, mut frames) = mpsc::unbounded();
    let session = ProtocolServerSession::run(inbound, outbound, config);
    let send = |kind: &str, data: Value| {
        let message = envelope::message(kind, &data, &ui, &server);
        let frame = codec::encode(&message, usize::MAX).unwrap();
        to_server.unbounded_send(frame).unwrap();
    };
    send(
        "hello",
        json!({
            "requestedVersion": 1,
            "capabilities": Channel::Conversations.capabilities(),
            "requiredCapabilities": ["stream.subscription.v1"],
            "encodings": ["json"],
        }),
    );
    let welcome = message(&mut frames).await;
    let id = welcome.data["sessionId"].clone();
    send("ready", json!({ "sessionId": id }));
    send(
        "stream.subscription.set",
        json!({ "sessionId": id, "subscriptionId": "sub_1",
            "streams": [{ "stream": conversation_stream("conv_1"), "processedSeq": 0 }] }),
    );
    assert_eq!(
        message(&mut frames).await.kind,
        "stream.subscription.updated"
    );

    let (changes, queue) = tokio::sync::mpsc::unbounded_channel();
    for _ in 0..2 {
        let change = Change::QueueChanged {
            conversation_id: "conv_1".into(),
            queue: Vec::new(),
        };
        assert!(changes.send(Message::Change(Arc::new(change))).is_ok());
    }
    tokio::spawn(deliver(
        engine,
        Arc::default(),
        session,
        Bounds::default(),
        queue,
    ));
    let mut notices = 0;
    while notices < 2 {
        let sent = message(&mut frames).await;
        assert_eq!(sent.kind, "event.notify");
        notices += sent.data["events"].as_array().unwrap().len();
    }
}
