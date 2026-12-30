//! The server's end.

use std::sync::Arc;
use std::time::Duration;

use iroh::endpoint::{Connection, Incoming, RelayMode, presets};
use iroh::{Endpoint, RelayUrl};
use tokio::sync::Semaphore;

use crate::{ALPN, Address, NOT_PAIRED, SecretKey, Stream};

const HANDSHAKE: Duration = Duration::from_secs(10);
/// Strangers can start handshakes; this bounds how many at once.
const HANDSHAKES: usize = 64;

#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    #[error("The relay address is not a valid URL.")]
    Relay,
    #[error("{0}")]
    Bind(String),
}

/// Listens for apps. Clones share the endpoint.
#[derive(Clone, Debug)]
pub struct Listener(Endpoint);

impl Listener {
    /// `relay` replaces the public relays.
    pub async fn bind(key: SecretKey, relay: Option<&str>) -> Result<Self, ServeError> {
        let mut builder = Endpoint::builder(presets::N0).proxy_from_env();
        if let Some(relay) = relay {
            let relay: RelayUrl = relay.parse().map_err(|_| ServeError::Relay)?;
            builder = builder.relay_mode(RelayMode::custom([relay]));
        }
        Self::with(builder, key).await
    }

    async fn with(builder: iroh::endpoint::Builder, key: SecretKey) -> Result<Self, ServeError> {
        let builder = builder.secret_key(key.0).alpns(vec![ALPN.to_vec()]);
        let endpoint = builder.bind().await;
        Ok(Self(endpoint.map_err(|e| ServeError::Bind(e.to_string()))?))
    }

    /// A listener that only a [`Link::local`] to its port reaches.
    #[cfg(any(test, feature = "testing"))]
    pub async fn local(key: SecretKey) -> Result<(Self, u16), ServeError> {
        let listener = Self::with(crate::local(), key).await?;
        let port = listener.0.bound_sockets()[0].port();
        Ok((listener, port))
    }

    pub fn address(&self) -> Address {
        Address(self.0.id())
    }

    /// Waits until a relay is connected, so that apps on other networks can
    /// reach this server.
    pub async fn online(&self) {
        self.0.online().await;
    }

    /// Hands every stream to `accept`, with the app's public key, until
    /// [`close`](Self::close). `admits` is asked for each stream: an app that was
    /// removed loses the connection it has.
    pub async fn serve(
        &self,
        admits: impl Fn(&str) -> bool + Send + Sync + 'static,
        accept: impl Fn(Stream, Arc<str>) + Send + Sync + 'static,
    ) {
        let (admits, accept) = (Arc::new(admits), Arc::new(accept));
        let handshakes = Arc::new(Semaphore::new(HANDSHAKES));
        while let Some(incoming) = self.0.accept().await {
            let Ok(permit) = handshakes.clone().try_acquire_owned() else {
                incoming.refuse();
                continue;
            };
            let (admits, accept) = (admits.clone(), accept.clone());
            tokio::spawn(async move {
                let connection = handshake(incoming).await;
                drop(permit);
                if let Some(connection) = connection {
                    streams(connection, &*admits, &*accept).await;
                }
            });
        }
    }

    /// Ends every connection.
    pub async fn close(&self) {
        self.0.close().await;
    }
}

async fn handshake(incoming: Incoming) -> Option<Connection> {
    let accepting = incoming.accept().ok()?;
    match tokio::time::timeout(HANDSHAKE, accepting).await.ok()? {
        Ok(connection) => Some(connection),
        Err(error) => {
            tracing::debug!(%error, "an iroh handshake failed");
            None
        }
    }
}

async fn streams(
    connection: Connection,
    admits: &(dyn Fn(&str) -> bool + Send + Sync),
    accept: &(dyn Fn(Stream, Arc<str>) + Send + Sync),
) {
    let peer: Arc<str> = connection.remote_id().to_string().into();
    // Before the first stream too: a stranger gets no idle connection.
    while admits(&peer) {
        let Ok((send, recv)) = connection.accept_bi().await else {
            return;
        };
        if !admits(&peer) {
            break;
        }
        accept(Stream { send, recv }, peer.clone());
    }
    connection.close(NOT_PAIRED, b"not paired");
}
