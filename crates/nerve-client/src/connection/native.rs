//! The desktop's socket: `tokio-tungstenite` on a thread of its own with a
//! small Tokio runtime.

use std::time::Duration;

use futures::stream::{SplitSink, SplitStream};
use futures::{SinkExt as _, StreamExt as _};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::{
    self, Message,
    client::IntoClientRequest as _,
    handshake::client::{Request, Response},
    http::HeaderValue,
};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use super::ConnectError;
use crate::DaemonTarget;
use crate::version::{accepts_version, refusal};

/// TCP to a web address, or a stream of the iroh link.
trait Io: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Io for T {}

type Socket = WebSocketStream<MaybeTlsStream<Box<dyn Io>>>;

pub(super) struct Sender(SplitSink<Socket, Message>);
pub(super) struct Receiver(SplitStream<Socket>);

/// Runs the future `actor` builds until it ends.
pub(super) fn spawn<F: Future<Output = ()> + 'static>(
    name: String,
    actor: impl FnOnce() -> F + Send + 'static,
) {
    std::thread::Builder::new()
        .name(name)
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("tokio runtime");
            runtime.block_on(actor());
        })
        .expect("spawn nerve-client thread");
}

pub(super) async fn sleep(duration: Duration) {
    tokio::time::sleep(duration).await;
}

pub(super) async fn connect(
    target: &DaemonTarget,
    path: &str,
) -> Result<(Sender, Receiver), ConnectError> {
    let unreachable = |e: anyhow::Error| ConnectError::Unreachable(format!("{e:#}"));
    let (url, token) = match target {
        DaemonTarget::Home(_) => {
            let daemon = target.read_daemon_file().map_err(unreachable)?;
            // On every connect: another daemon may have replaced the one before.
            if !accepts_version(&daemon.version) {
                return Err(ConnectError::Unreachable(refusal(&daemon.version)));
            }
            let token = target.read_token().map_err(unreachable)?;
            // Always loopback: the local token is only accepted from a
            // loopback peer and Host.
            (format!("ws://127.0.0.1:{}{path}", daemon.port), token)
        }
        DaemonTarget::Server(remote) => {
            // `http` to `ws`, `https` to `wss`.
            let base = remote.base().replacen("http", "ws", 1);
            (format!("{base}{path}"), remote.credential())
        }
    };
    let mut request = url
        .as_str()
        .into_client_request()
        .map_err(|e| ConnectError::Failed(e.to_string()))?;
    let bearer = HeaderValue::from_str(&format!("Bearer {token}"))
        .map_err(|e| ConnectError::Failed(e.to_string()))?;
    request.headers_mut().insert("authorization", bearer);
    let socket = match target {
        DaemonTarget::Home(_) => connect_local(request).await,
        DaemonTarget::Server(remote) => match remote.link() {
            Some(link) => connect_over(request, link).await,
            None => connect_to(request, remote.origin()).await,
        },
    };
    match socket {
        Ok((socket, _)) => {
            let (sink, stream) = socket.split();
            Ok((Sender(sink), Receiver(stream)))
        }
        Err(e) => {
            // Unless the other channel has just taken a rotated credential,
            // a refused one is refused for good.
            if let tungstenite::Error::Http(response) = &e
                && response.status().as_u16() == 401
                && let DaemonTarget::Server(remote) = target
                && remote.credential() == token
            {
                return Err(ConnectError::SignedOut(remote.signed_out()));
            }
            if let DaemonTarget::Server(remote) = target
                && let Some(link) = remote.link()
            {
                return Err(if link.refused() {
                    ConnectError::SignedOut(remote.signed_out())
                } else {
                    // Finding the server costs lookups: wait longer each time.
                    ConnectError::Failed(format!("connecting to {}: {e}", remote.origin()))
                });
            }
            let reason = format!("connecting to {url}: {e}");
            Err(if is_unreachable(&e) {
                ConnectError::Unreachable(reason)
            } else {
                ConnectError::Failed(reason)
            })
        }
    }
}

async fn connect_local(request: Request) -> Result<(Socket, Response), tungstenite::Error> {
    let port = request.uri().port_u16().unwrap_or_default();
    let stream = TcpStream::connect(("127.0.0.1", port)).await?;
    let stream: Box<dyn Io> = Box::new(stream);
    tokio_tungstenite::client_async_tls_with_config(request, stream, None, None).await
}

/// A socket on a stream of its own, which iroh encrypts.
async fn connect_over(
    request: Request,
    link: &nerve_iroh::Link,
) -> Result<(Socket, Response), tungstenite::Error> {
    let stream = link.open().await.map_err(std::io::Error::other)?;
    let stream: Box<dyn Io> = Box::new(stream);
    tokio_tungstenite::client_async_tls_with_config(request, stream, None, None).await
}

/// A socket to a remote daemon: through the system's proxy when it names one,
/// with TLS against the system's certificates.
async fn connect_to(
    request: Request,
    origin: &str,
) -> Result<(Socket, Response), tungstenite::Error> {
    use std::io::{Error, ErrorKind};
    let invalid = |what: &str| tungstenite::Error::Io(Error::new(ErrorKind::InvalidInput, what));
    let url = url::Url::parse(origin).map_err(|_| invalid("invalid daemon URL"))?;
    let host = url
        .host_str()
        .ok_or_else(|| invalid("the daemon URL has no host"))?;
    let port = url
        .port_or_known_default()
        .ok_or_else(|| invalid("the daemon URL has no port"))?;
    let stream = match crate::proxy::for_url(origin) {
        Some(proxy) => tunnel(&proxy, host, port).await?,
        None => {
            let host = host.trim_start_matches('[').trim_end_matches(']');
            TcpStream::connect((host, port)).await?
        }
    };
    let stream: Box<dyn Io> = Box::new(stream);
    let connector = (url.scheme() == "https").then(tls).transpose()?;
    tokio_tungstenite::client_async_tls_with_config(request, stream, None, connector).await
}

fn tls() -> Result<tokio_tungstenite::Connector, tungstenite::Error> {
    use rustls_platform_verifier::BuilderVerifierExt as _;
    let failed = |e: rustls::Error| tungstenite::Error::Io(std::io::Error::other(e));
    let provider = std::sync::Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(failed)?
        .with_platform_verifier()
        .map_err(failed)?
        .with_no_client_auth();
    Ok(tokio_tungstenite::Connector::Rustls(std::sync::Arc::new(
        config,
    )))
}

/// A connection to `host:port` through an HTTP proxy's `CONNECT`.
async fn tunnel(proxy: &crate::proxy::Proxy, host: &str, port: u16) -> std::io::Result<TcpStream> {
    use std::io::Error;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let mut stream = TcpStream::connect((proxy.host.as_str(), proxy.port)).await?;
    let authorization = proxy
        .authorization()
        .map(|value| format!("Proxy-Authorization: {value}\r\n"))
        .unwrap_or_default();
    let request =
        format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n{authorization}\r\n");
    stream.write_all(request.as_bytes()).await?;
    // Byte by byte: what follows the headers belongs to the tunnel.
    let mut reply = Vec::new();
    while !reply.ends_with(b"\r\n\r\n") {
        if reply.len() > 16 * 1024 {
            return Err(Error::other("the proxy's reply is too long"));
        }
        reply.push(stream.read_u8().await?);
    }
    let status = String::from_utf8_lossy(&reply);
    let status = status.lines().next().unwrap_or_default();
    if status.split_whitespace().nth(1) != Some("200") {
        return Err(Error::other(format!("the proxy refused: {status}")));
    }
    Ok(stream)
}

/// Refused or reset (no daemon on the port), or a daemon that is still
/// starting (`/ws/*` answers 503 until storage is ready).
fn is_unreachable(error: &tungstenite::Error) -> bool {
    match error {
        tungstenite::Error::Io(_) => true,
        tungstenite::Error::Http(response) => response.status().as_u16() == 503,
        _ => false,
    }
}

impl Sender {
    pub(super) async fn send(&mut self, text: String) -> Result<(), String> {
        self.0
            .send(Message::text(text))
            .await
            .map_err(|e| e.to_string())
    }

    pub(super) async fn close(&mut self) {
        let _ = self.0.close().await;
    }
}

impl Receiver {
    /// The next text frame, or why there are no more. Cancel-safe.
    pub(super) async fn next(&mut self) -> Result<String, String> {
        loop {
            match self.0.next().await {
                Some(Ok(Message::Text(text))) => return Ok(text.as_str().to_string()),
                Some(Ok(Message::Close(close))) => {
                    return Err(format!("daemon closed the connection: {close:?}"));
                }
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(e.to_string()),
                None => return Err("connection ended".into()),
            }
        }
    }
}
