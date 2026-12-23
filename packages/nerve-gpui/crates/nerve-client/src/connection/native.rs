//! The desktop's socket: `tokio-tungstenite` on a thread of its own with a
//! small Tokio runtime.

use std::time::Duration;

use futures::stream::{SplitSink, SplitStream};
use futures::{SinkExt as _, StreamExt as _};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::{
    self, Message, client::IntoClientRequest as _, http::HeaderValue,
};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use super::ConnectError;
use crate::DaemonTarget;
use crate::version::{accepts_version, refusal};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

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
    let daemon = target.read_daemon_file().map_err(unreachable)?;
    // On every connect: another daemon may have replaced the one before.
    if !accepts_version(&daemon.version) {
        return Err(ConnectError::Unreachable(refusal(&daemon.version)));
    }
    let token = target.read_token().map_err(unreachable)?;
    // Always loopback: the local token is only accepted from a loopback peer and Host.
    let url = format!("ws://127.0.0.1:{}{path}", daemon.port);
    let mut request = url
        .as_str()
        .into_client_request()
        .map_err(|e| ConnectError::Failed(e.to_string()))?;
    let bearer = HeaderValue::from_str(&format!("Bearer {token}"))
        .map_err(|e| ConnectError::Failed(e.to_string()))?;
    request.headers_mut().insert("authorization", bearer);
    match tokio_tungstenite::connect_async(request).await {
        Ok((socket, _)) => {
            let (sink, stream) = socket.split();
            Ok((Sender(sink), Receiver(stream)))
        }
        Err(e) => {
            let reason = format!("connecting to {url}: {e}");
            Err(if is_unreachable(&e) {
                ConnectError::Unreachable(reason)
            } else {
                ConnectError::Failed(reason)
            })
        }
    }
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
