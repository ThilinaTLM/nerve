//! An app's end: one connection to its server, opened again when it was lost.

use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;

use iroh::endpoint::{Connection, ConnectionError, presets};
use iroh::{Endpoint, EndpointAddr};
use tokio::runtime::Runtime;

use crate::{ALPN, Address, NOT_PAIRED, SecretKey, Stream};

/// Finding the server and, from another network, reaching it through a relay.
const CONNECT: Duration = Duration::from_secs(20);

/// iroh's own tasks. They outlive the threads that open streams.
static RUNTIME: LazyLock<Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("nerve-iroh")
        .enable_all()
        .build()
        .expect("tokio runtime")
});

#[derive(Debug, Clone, thiserror::Error)]
pub enum OpenError {
    /// The server does not know this app's key.
    #[error("The server does not know this device.")]
    NotPaired,
    #[error("{0}")]
    Unreachable(String),
}

fn unreachable(error: impl std::fmt::Display) -> OpenError {
    OpenError::Unreachable(error.to_string())
}

#[derive(Default)]
struct State {
    endpoint: Option<Endpoint>,
    connection: Option<Connection>,
}

struct Inner {
    server: EndpointAddr,
    key: SecretKey,
    builder: fn() -> iroh::endpoint::Builder,
    /// Held while connecting, so that everyone waits for the same connection.
    state: tokio::sync::Mutex<State>,
    /// The latest connection, readable without waiting.
    latest: Mutex<Option<Connection>>,
}

/// The way to one server.
pub struct Link(std::sync::Arc<Inner>);

impl Link {
    pub fn new(server: Address, key: SecretKey) -> Self {
        Self::with(server.0.into(), key, || {
            Endpoint::builder(presets::N0).proxy_from_env()
        })
    }

    /// The way to a [`Listener::local`](crate::Listener::local) on `port`.
    #[cfg(any(test, feature = "testing"))]
    pub fn local(server: Address, port: u16, key: SecretKey) -> Self {
        let server = EndpointAddr::new(server.0).with_ip_addr(([127, 0, 0, 1], port).into());
        Self::with(server, key, crate::local)
    }

    fn with(
        server: EndpointAddr,
        key: SecretKey,
        builder: fn() -> iroh::endpoint::Builder,
    ) -> Self {
        Self(std::sync::Arc::new(Inner {
            server,
            key,
            builder,
            state: tokio::sync::Mutex::default(),
            latest: Mutex::default(),
        }))
    }

    /// A new stream, on any executor.
    pub async fn open(&self) -> Result<Stream, OpenError> {
        let inner = self.0.clone();
        let opened = RUNTIME.spawn(async move {
            tokio::time::timeout(CONNECT, inner.open())
                .await
                .unwrap_or_else(|_| Err(unreachable("The server did not answer.")))
        });
        opened.await.map_err(unreachable)?
    }

    /// Runs `work` on iroh's threads and waits for it. For threads that may block.
    pub fn block_on<T>(work: impl Future<Output = T>) -> T {
        RUNTIME.block_on(work)
    }

    /// Whether the server closed the latest connection because it does not know
    /// this app: a stream may open before that arrives and then only break.
    pub fn refused(&self) -> bool {
        let latest = self.0.latest.lock().unwrap_or_else(PoisonError::into_inner);
        latest
            .as_ref()
            .and_then(Connection::close_reason)
            .is_some_and(|reason| is_refusal(&reason))
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        let inner = self.0.clone();
        RUNTIME.spawn(async move {
            if let Some(endpoint) = inner.state.lock().await.endpoint.take() {
                endpoint.close().await;
            }
        });
    }
}

impl Inner {
    async fn open(&self) -> Result<Stream, OpenError> {
        let connection = self.connection().await?;
        match connection.open_bi().await {
            Ok((send, recv)) => Ok(Stream { send, recv }),
            Err(reason) if is_refusal(&reason) => Err(OpenError::NotPaired),
            Err(reason) => Err(unreachable(reason)),
        }
    }

    async fn connection(&self) -> Result<Connection, OpenError> {
        let mut state = self.state.lock().await;
        if let Some(connection) = &state.connection
            && connection.close_reason().is_none()
        {
            return Ok(connection.clone());
        }
        let endpoint = match &state.endpoint {
            Some(endpoint) => endpoint.clone(),
            None => {
                let builder = (self.builder)().secret_key(self.key.0.clone());
                let endpoint = builder.bind().await.map_err(unreachable)?;
                state.endpoint.insert(endpoint).clone()
            }
        };
        let connection = endpoint
            .connect(self.server.clone(), ALPN)
            .await
            .map_err(unreachable)?;
        *self.latest.lock().unwrap_or_else(PoisonError::into_inner) = Some(connection.clone());
        Ok(state.connection.insert(connection).clone())
    }
}

fn is_refusal(reason: &ConnectionError) -> bool {
    matches!(reason, ConnectionError::ApplicationClosed(close) if close.error_code == NOT_PAIRED)
}
