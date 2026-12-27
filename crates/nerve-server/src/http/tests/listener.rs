use std::sync::Arc;

use axum::Extension;
use axum::Router;
use axum::routing::get;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_util::sync::CancellationToken;

use super::*;
use crate::http::client::{ClientResolution, ConnInfo};
use crate::http::host::{HostAllowlist, HostSources};

/// The tunnel listener answers to the tunnel's host only.
struct Tunnel;

impl HostSources for Tunnel {
    fn tunnel_host(&self) -> Option<String> {
        Some("localhost".to_owned())
    }
}

fn front() -> Arc<Front> {
    let router = Router::new().route(
        "/via",
        get(|Extension(conn): Extension<ConnInfo>| async move { conn.via_tunnel.to_string() }),
    );
    let allowlist = HostAllowlist::new("127.0.0.1", "", Arc::new(Tunnel));
    Front::new(allowlist, ClientResolution::default, router)
}

async fn ask(port: u16) -> (TcpStream, String) {
    let mut client = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    client
        .write_all(b"GET /via HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .await
        .unwrap();
    let mut reply = Vec::new();
    let mut chunk = [0; 1024];
    while !(reply.ends_with(b"true") || reply.ends_with(b"false")) {
        let read = client.read(&mut chunk).await.unwrap();
        assert!(read > 0, "the connection ended early");
        reply.extend_from_slice(&chunk[..read]);
    }
    (client, String::from_utf8(reply).unwrap())
}

#[tokio::test]
async fn marks_every_tunnel_connection_and_cuts_it_off_when_closed() {
    let front = front();
    let stop = CancellationToken::new();
    for via_tunnel in [true, false] {
        let socket = bind("127.0.0.1", 0).await.unwrap();
        let port = socket.local_addr().unwrap().port();
        tokio::spawn(serve(socket, front.clone(), via_tunnel, None, stop.clone()));
        let (mut client, reply) = ask(port).await;
        assert!(reply.ends_with(&via_tunnel.to_string()), "{reply}");
        if !via_tunnel {
            stop.cancel();
            let mut rest = Vec::new();
            let ended = client.read_to_end(&mut rest);
            tokio::time::timeout(std::time::Duration::from_secs(2), ended)
                .await
                .expect("the connection stayed open")
                .ok();
        }
    }
}

#[tokio::test]
async fn localhost_listens_where_local_clients_connect() {
    let listener = bind("LocalHost", 0).await.unwrap();
    assert_eq!(listener.local_addr().unwrap().ip().to_string(), "127.0.0.1");
}
