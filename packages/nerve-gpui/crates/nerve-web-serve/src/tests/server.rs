use std::net::Ipv4Addr;

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use super::*;

/// A server whose daemon is `daemon`; returns its address.
async fn start(daemon: SocketAddr) -> SocketAddr {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    let files = Files::Directory("/nonexistent".into());
    tokio::spawn(serve(listener, files, Arc::new(move || Ok(daemon))));
    address
}

/// Reads up to the blank line after the headers.
async fn read_head(stream: &mut TcpStream) -> String {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.push(stream.read_u8().await.unwrap());
    }
    String::from_utf8(head).unwrap().to_lowercase()
}

#[tokio::test]
async fn the_daemon_gets_the_browsers_own_identity() {
    let daemon = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let address = start(daemon.local_addr().unwrap()).await;
    let mut browser = TcpStream::connect(address).await.unwrap();
    browser
        .write_all(
            b"GET /api/access/session?x=1 HTTP/1.1\r\nHost: nerve.test:1\r\n\
              Origin: http://nerve.test:1\r\nCookie: nerve_session=nd_a\r\n\
              X-Forwarded-For: 203.0.113.9\r\n\r\n",
        )
        .await
        .unwrap();
    let (mut upstream, _) = daemon.accept().await.unwrap();
    let head = read_head(&mut upstream).await;
    assert!(head.starts_with("get /api/access/session?x=1 http/1.1"));
    for line in [
        "host: nerve.test:1",
        "origin: http://nerve.test:1",
        "cookie: nerve_session=nd_a",
        "x-forwarded-for: 203.0.113.9",
    ] {
        assert!(head.contains(line), "{line} missing from {head}");
    }
    assert!(!head.contains("authorization"), "{head}");
}

#[tokio::test]
async fn a_websocket_carries_bytes_both_ways() {
    let daemon = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let address = start(daemon.local_addr().unwrap()).await;
    let mut browser = TcpStream::connect(address).await.unwrap();
    browser
        .write_all(
            b"GET /ws/conversations HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\n\
              Upgrade: websocket\r\n\r\n",
        )
        .await
        .unwrap();
    let (mut upstream, _) = daemon.accept().await.unwrap();
    assert!(
        read_head(&mut upstream)
            .await
            .contains("upgrade: websocket")
    );
    upstream
        .write_all(
            b"HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\n\
              Upgrade: websocket\r\n\r\nhello",
        )
        .await
        .unwrap();
    assert!(read_head(&mut browser).await.starts_with("http/1.1 101"));
    let mut bytes = [0; 5];
    browser.read_exact(&mut bytes).await.unwrap();
    assert_eq!(&bytes, b"hello");
    browser.write_all(b"reply").await.unwrap();
    upstream.read_exact(&mut bytes).await.unwrap();
    assert_eq!(&bytes, b"reply");
}

#[tokio::test]
async fn an_unreachable_daemon_is_a_503_with_a_reason() {
    let closed = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let daemon = closed.local_addr().unwrap();
    drop(closed);
    let mut browser = TcpStream::connect(start(daemon).await).await.unwrap();
    browser
        .write_all(b"GET /api/lifecycle HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut reply = String::new();
    browser.read_to_string(&mut reply).await.unwrap();
    assert!(reply.starts_with("HTTP/1.1 503"), "{reply}");
    assert!(reply.contains("DAEMON_UNREACHABLE"), "{reply}");
}
