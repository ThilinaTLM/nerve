use std::time::Duration;

use futures::StreamExt;
use futures::channel::mpsc;
use nerve_contracts::{NerveMessage, PeerDescriptor, PeerRole};
use nerve_core::{Options, RandomIds, SystemClock};
use nerve_protocol::dispatch::{Channel, Dispatcher, Operations};
use nerve_protocol::server::{Outbound, ProtocolServerSession, SessionConfig};
use nerve_protocol::{codec, envelope};
use nerve_storage::db::Db;
use tokio::sync::Notify;

use super::*;

/// Holds no events. The stream `conversation:held` answers once released.
#[derive(Default)]
struct Empty {
    release: Arc<Notify>,
}

#[async_trait]
impl StreamSource for Empty {
    async fn bounds(&self, stream: &str) -> Result<Option<u64>, ApiError> {
        if stream == conversation_stream("held") {
            self.release.notified().await;
        }
        Ok(Some(0))
    }

    async fn read(&self, _: &str, _: u64, _: u64) -> Result<Vec<EventEnvelope>, ApiError> {
        Ok(Vec::new())
    }
}

fn head(name: usize) -> Message {
    Message::Change(Arc::new(Change::HeadChanged {
        conversation_id: "conv_1".into(),
        head_event_id: Some(format!("evt_{name}")),
    }))
}

/// Delivery waits for the session to write it.
fn reset() -> Message {
    Message::Change(Arc::new(Change::Live {
        conversation_id: "conv_1".into(),
        delta: serde_json::from_value(json!({ "type": "assistant_reset", "turnId": "turn_1" }))
            .unwrap(),
    }))
}

/// A subscribed session and the delivery of its live conversation `conv_1`.
struct Subscriber {
    _home: tempfile::TempDir,
    release: Arc<Notify>,
    ui: PeerDescriptor,
    server: PeerDescriptor,
    session_id: Value,
    to_server: mpsc::UnboundedSender<String>,
    frames: mpsc::Receiver<Outbound>,
    changes: UnboundedSender<Message>,
    delivery: Delivery,
}

impl Subscriber {
    async fn new() -> Self {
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
            limits: nerve_core::Limits {
                model_runs: 10,
                parallel_tools: 4,
            },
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
        let source = Empty::default();
        let release = source.release.clone();
        config.streams = Some(Arc::new(source));
        let (to_server, inbound) = mpsc::unbounded();
        // A client that reads nothing stalls the socket at once.
        let (outbound, frames) = mpsc::channel(0);
        let session = ProtocolServerSession::run(inbound, outbound, config);
        let (changes, queue) = tokio::sync::mpsc::unbounded_channel();
        let mut delivery = Delivery::new(engine, Arc::default(), session, Bounds::default(), queue);
        delivery.sent.insert(conversation_stream("conv_1"), 0);
        let mut subscriber = Self {
            _home: home,
            release,
            ui,
            server,
            session_id: Value::Null,
            to_server,
            frames,
            changes,
            delivery,
        };
        subscriber.send(
            "hello",
            json!({
                "requestedVersion": 1,
                "capabilities": Channel::Conversations.capabilities(),
                "requiredCapabilities": ["stream.subscription.v1"],
                "encodings": ["json"],
            }),
        );
        let welcome = subscriber.message().await;
        subscriber.session_id = welcome.data["sessionId"].clone();
        subscriber.send("ready", json!({ "sessionId": subscriber.session_id }));
        subscriber.subscribe("conv_1");
        assert_eq!(
            subscriber.message().await.kind,
            "stream.subscription.updated"
        );
        subscriber
    }

    fn send(&self, kind: &str, data: Value) {
        let message = envelope::message(kind, &data, &self.ui, &self.server);
        let frame = codec::encode(&message, usize::MAX).unwrap();
        self.to_server.unbounded_send(frame).unwrap();
    }

    fn subscribe(&self, conversation: &str) {
        self.send(
            "stream.subscription.set",
            json!({ "sessionId": self.session_id, "subscriptionId": "sub_1",
                "streams": [{ "stream": conversation_stream(conversation), "processedSeq": 0 }] }),
        );
    }

    async fn frame(&mut self) -> Outbound {
        let frame = tokio::time::timeout(Duration::from_secs(5), self.frames.next()).await;
        frame.expect("no frame").expect("the session closed")
    }

    async fn message(&mut self) -> NerveMessage {
        match self.frame().await {
            Outbound::Text(text) => codec::decode(&text, usize::MAX).unwrap(),
            close @ Outbound::Close { .. } => panic!("unexpected {close:?}"),
        }
    }
}

/// State notices not yet written are merged: what is guaranteed is that the
/// newest arrives, after any others, and never an older one after it.
#[tokio::test]
async fn a_client_that_stops_reading_holds_nothing_up_and_gets_the_newest_state() {
    let subscriber = Subscriber::new().await;
    for name in 0..100 {
        assert!(subscriber.changes.send(reset()).is_ok());
        assert!(subscriber.changes.send(head(name)).is_ok());
    }
    let Subscriber {
        delivery,
        changes,
        mut frames,
        ..
    } = subscriber;
    // Without senders delivery returns once it has taken every change, which it
    // must while nothing is read.
    drop(changes);
    tokio::time::timeout(Duration::from_secs(5), delivery.run())
        .await
        .expect("delivery waits for the client");
    let mut heads = Vec::new();
    while heads.last() != Some(&99) {
        let frame = tokio::time::timeout(Duration::from_secs(5), frames.next()).await;
        let Some(Outbound::Text(text)) = frame.expect("no frame") else {
            panic!("the session closed");
        };
        let message: NerveMessage = codec::decode(&text, usize::MAX).unwrap();
        for event in message.data["events"].as_array().unwrap() {
            if let Some(id) = event["data"]["headEventId"].as_str() {
                heads.push(id[4..].parse::<usize>().unwrap());
            }
        }
    }
    assert!(heads.is_sorted(), "{heads:?}");
}

#[tokio::test]
async fn too_many_changes_behind_a_flush_close_the_session() {
    let subscriber = Subscriber::new().await;
    // The session answers nothing, a flush included, until released.
    subscriber.subscribe("held");
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert!(subscriber.changes.send(reset()).is_ok());
    for name in 0..=MAX_ITEMS {
        assert!(subscriber.changes.send(head(name)).is_ok());
    }
    let release = subscriber.release.clone();
    let Subscriber {
        delivery,
        mut frames,
        ..
    } = subscriber;
    tokio::time::timeout(Duration::from_secs(5), delivery.run())
        .await
        .expect("delivery goes on holding changes");
    release.notify_one();
    let close = tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(frame) = frames.next().await {
            if let Outbound::Close { code, reason } = frame {
                return Some((code, reason));
            }
        }
        None
    })
    .await;
    assert_eq!(close.unwrap(), Some((1013, "resync_required".to_owned())));
}
