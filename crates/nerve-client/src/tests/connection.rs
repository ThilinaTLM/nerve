use futures::executor::block_on;
use futures::{SinkExt as _, StreamExt as _};
use nerve_contracts::ProjectListParams;
use nerve_contracts::operations::{GitWorkspaceSnapshotGet, ProjectList};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};

use serde_json::json;

use super::*;
use crate::test_support::TestHome;

type Socket = WebSocketStream<TcpStream>;

async fn read(socket: &mut Socket) -> Value {
    let frame = socket.next().await.unwrap().unwrap();
    serde_json::from_str(frame.to_text().unwrap()).unwrap()
}

async fn write(socket: &mut Socket, kind: &str, reply_to: Option<&Value>, data: Value) {
    let mut message = json!({
        "protocol": "nerve",
        "version": 1,
        "id": format!("msg_{kind}"),
        "kind": kind,
        "ts": "2026-01-01T00:00:00.000Z",
        "source": { "role": "workbench_server", "id": "srv" },
        "target": { "role": "ui" },
        "data": data,
    });
    if let Some(id) = reply_to {
        message["replyTo"] = id.clone();
    }
    let _ = socket.send(Message::text(message.to_string())).await;
}

/// Accepts one connection and completes the handshake.
#[allow(clippy::result_large_err)] // the callback's type is tungstenite's
async fn accept(listener: &TcpListener) -> Socket {
    let (stream, _) = listener.accept().await.unwrap();
    let check = |request: &Request, response: Response| {
        assert_eq!(request.uri().path(), "/ws/workbench");
        assert_eq!(request.headers()["authorization"], "Bearer secret");
        Ok(response)
    };
    let mut socket = tokio_tungstenite::accept_hdr_async(stream, check)
        .await
        .unwrap();
    let hello = read(&mut socket).await;
    assert_eq!(hello["kind"], "hello");
    let welcome = json!({
        "sessionId": "s1",
        "acceptingPeer": { "role": "workbench_server", "id": "srv" },
        "acceptedVersion": 1,
        "capabilities": [],
        "encoding": "json",
        "limits": { "maxMessageBytes": 1000000, "maxBatchEvents": 100, "maxBatchBytes": 1000000 },
        "heartbeat": { "intervalMs": 1000, "timeoutMs": 60000 },
    });
    write(&mut socket, "welcome", Some(&hello["id"]), welcome).await;
    assert_eq!(read(&mut socket).await["kind"], "ready");
    socket
}

/// Connects, answers a request, sends heartbeats, and after the daemon drops
/// the connection fails what is in flight and connects again.
#[test]
fn a_session_answers_requests_and_reconnects() {
    let (port, bound) = std::sync::mpsc::channel();
    let server = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async move {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            port.send(listener.local_addr().unwrap().port()).unwrap();
            let mut socket = accept(&listener).await;
            let request = read(&mut socket).await;
            assert_eq!(request["data"]["method"], ProjectList::METHOD);
            let answer = json!({ "ok": true, "method": ProjectList::METHOD, "result": [] });
            write(&mut socket, "response", Some(&request["id"]), answer).await;
            assert_eq!(read(&mut socket).await["kind"], "heartbeat");
            // The next request is left unanswered.
            while read(&mut socket).await["kind"] != "request" {}
            drop(socket);
            let mut socket = accept(&listener).await;
            while read(&mut socket).await["kind"] != "goodbye" {}
        });
    });
    let home = TestHome::new(bound.recv().unwrap());
    let (client, mut events) = Client::connect(home.target(), Channel::Workbench);
    block_on(async {
        assert!(matches!(events.next().await, Some(ClientEvent::Connecting)));
        assert!(matches!(
            events.next().await,
            Some(ClientEvent::Connected { .. })
        ));
        let projects = client.request_json::<ProjectList>(json!({})).await;
        assert_eq!(projects.unwrap(), json!([]));
        // Long enough for the first heartbeat, which the server waits for.
        std::thread::sleep(Duration::from_millis(1500));
        let lost = client.request_json::<ProjectList>(json!({})).await;
        assert!(matches!(lost, Err(ClientError::Disconnected)), "{lost:?}");
        assert!(matches!(
            events.next().await,
            Some(ClientEvent::Disconnected { .. })
        ));
        assert!(matches!(
            events.next().await,
            Some(ClientEvent::Connected { .. })
        ));
    });
    drop(client);
    server.join().unwrap();
}

/// A daemon of another version is named, and never gets a session.
#[test]
fn a_daemon_of_another_version_is_refused() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let home = TestHome::of_version(listener.local_addr().unwrap().port(), "0.0.1");
    let (_client, mut events) = Client::connect(home.target(), Channel::Workbench);
    block_on(async {
        assert!(matches!(events.next().await, Some(ClientEvent::Connecting)));
        let Some(ClientEvent::Disconnected { reason, .. }) = events.next().await else {
            panic!("connected");
        };
        assert!(reason.contains("0.0.1"), "{reason}");
    });
    listener.set_nonblocking(true).unwrap();
    assert!(listener.accept().is_err());
}

struct NoStore;

impl crate::CredentialStore for NoStore {
    fn load(&self, _: &str) -> Option<String> {
        None
    }
    fn save(&self, _: &str, _: &str) {}
    fn forget(&self, _: &str) {}
}

/// A revoked device is told so once, and its connection does not come back:
/// retrying a refused credential would lock the address out.
#[test]
fn a_remote_daemon_that_refuses_the_credential_ends_the_connection() {
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = stream.read(&mut [0; 4096]);
        let _ = stream.write_all(b"HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\n\r\n");
    });
    let remote =
        crate::RemoteServer::new(origin, None, "secret".into(), std::sync::Arc::new(NoStore));
    let target = DaemonTarget::Server(std::sync::Arc::new(remote));
    let (_client, mut events) = Client::connect(target, Channel::Workbench);
    block_on(async {
        assert!(matches!(events.next().await, Some(ClientEvent::Connecting)));
        let Some(ClientEvent::SignedOut { reason }) = events.next().await else {
            panic!("retrying");
        };
        assert!(reason.contains("--pair-code"), "{reason}");
        assert!(events.next().await.is_none());
    });
}

#[test]
fn a_scripted_client_answers_by_method() {
    let client = Client::scripted(|method, _| (method == "project.list").then(|| json!([])));
    let projects = block_on(client.request::<ProjectList>(&ProjectListParams::default()));
    assert!(projects.unwrap().0.is_empty());
    let git = block_on(client.request_json::<GitWorkspaceSnapshotGet>(json!({})));
    assert!(matches!(git, Err(ClientError::NotConnected)));
}
