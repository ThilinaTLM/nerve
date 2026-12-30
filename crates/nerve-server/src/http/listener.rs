//! Our own accept loop with HTTP/1.1: each connection carries how it arrived,
//! and every way in shares it.

use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::Request;
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::{HttpService, service_fn};
use hyper_util::rt::{TokioIo, TokioTimer};
use socket2::{Domain, Protocol, Socket, Type};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, TcpStream};
use tokio_util::sync::CancellationToken;

use super::app::Front;
use super::client::ConnInfo;

/// Node's bound on receiving request headers. It also closes idle connections.
pub const HEADER_TIMEOUT: Duration = Duration::from_secs(60);
const BACKLOG: i32 = 511;

/// One listener on the first resolved address of `host`; `::` also accepts IPv4.
/// `localhost` is `127.0.0.1`, where the local clients connect: macOS and Windows
/// resolve it to `::1` first. Needs a Tokio runtime.
pub async fn bind(host: &str, port: u16) -> io::Result<TcpListener> {
    let host = if host.eq_ignore_ascii_case("localhost") {
        "127.0.0.1"
    } else {
        host
    };
    let address: SocketAddr = tokio::net::lookup_host((host, port))
        .await?
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no address for {host}")))?;
    let socket = Socket::new(
        Domain::for_address(address),
        Type::STREAM,
        Some(Protocol::TCP),
    )?;
    if address.is_ipv6() {
        socket.set_only_v6(false)?;
    }
    // A restart must be able to bind at once. On Windows the option would let a
    // second process take the port.
    #[cfg(unix)]
    socket.set_reuse_address(true)?;
    socket.set_nonblocking(true)?;
    socket.bind(&address.into())?;
    socket.listen(BACKLOG)?;
    TcpListener::from_std(socket.into())
}

/// Cancelled when the listener of a request's connection closes; an upgraded
/// socket ends with it.
#[derive(Clone)]
pub struct ConnectionStop(pub CancellationToken);

/// Accepts until `stop` is cancelled.
pub async fn accept(
    listener: TcpListener,
    stop: &CancellationToken,
    mut each: impl FnMut(TcpStream, SocketAddr),
) {
    loop {
        let accepted = tokio::select! {
            () = stop.cancelled() => return,
            accepted = listener.accept() => accepted,
        };
        match accepted {
            Ok((stream, peer)) => {
                let _ = stream.set_nodelay(true);
                each(stream, peer);
            }
            Err(error) => {
                // Out of file descriptors, or a connection reset before accept.
                tracing::warn!(%error, "cannot accept a connection");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
}

/// Serves plain HTTP until `stop` is cancelled, which also closes the connections.
pub async fn serve(
    listener: TcpListener,
    front: Arc<Front>,
    via_tunnel: bool,
    stop: CancellationToken,
) {
    accept(listener, &stop, |stream, peer| {
        let conn = ConnInfo {
            peer: Some(peer.ip()),
            via_tunnel,
            ..ConnInfo::default()
        };
        tokio::spawn(connection(stream, front.clone(), conn, stop.child_token()));
    })
    .await;
}

/// Serves one connection over `io`, which a TLS listener has already unwrapped.
pub async fn connection<I>(io: I, front: Arc<Front>, conn: ConnInfo, stop: CancellationToken)
where
    I: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let ends = ConnectionStop(stop.clone());
    let service = service_fn(move |request: Request<Incoming>| {
        let (front, ends, conn) = (front.clone(), ends.clone(), conn.clone());
        let mut request = request.map(Body::new);
        request.extensions_mut().insert(ends);
        async move { front.handle(request, conn).await }
    });
    serve_io(io, service, stop).await;
}

/// HTTP/1.1 over `io` for any service.
pub async fn serve_io<I, S>(io: I, service: S, stop: CancellationToken)
where
    I: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    S: HttpService<Incoming, ResBody = Body> + Send,
    S::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
    S::Future: Send,
{
    let serving = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(HEADER_TIMEOUT)
        .serve_connection(TokioIo::new(io), service)
        .with_upgrades();
    tokio::select! {
        result = serving => {
            if let Err(error) = result {
                tracing::debug!(%error, "a connection ended with an error");
            }
        }
        () = stop.cancelled() => {}
    }
}

#[cfg(test)]
#[path = "tests/listener.rs"]
mod tests;
