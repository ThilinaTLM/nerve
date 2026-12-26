//! What services use of the protocol: publishing notices, registering operation
//! handlers, and (for the engine) reading conversation streams. `nerve-server`
//! implements the sink and the adapter to the streams.

use std::future::Future;
use std::sync::Arc;

use async_trait::async_trait;
use futures::future::{BoxFuture, FutureExt};
use nerve_contracts::{ApiError, Contract, EventEnvelope, Operation, PeerDescriptor};
use serde_json::{Map, Value};
use tokio_util::sync::CancellationToken;

/// Client notices: ordered and best effort. Services cannot subscribe.
pub trait NoticeSink: Send + Sync {
    /// To all clients.
    fn publish(&self, event_type: &str, data: Value);
    /// To the named connections (`Ctx::monitor_owner`).
    fn publish_to(&self, connections: &[String], event_type: &str, data: Value);
    /// Launch output: may be dropped before anything else.
    fn publish_ephemeral(&self, event_type: &str, data: Value) {
        self.publish(event_type, data);
    }
}

/// What a handler knows about its caller.
#[derive(Clone, Debug, Default)]
pub struct Ctx {
    /// The client of a session; `None` over HTTP.
    pub peer: Option<PeerDescriptor>,
    /// Negotiated by the session; empty over HTTP.
    pub capabilities: Arc<[String]>,
    /// Identifies the connection, for watches and notices to one client.
    pub monitor_owner: Option<String>,
    /// Cancelled when the server shuts down, never by a disconnect.
    pub cancel: CancellationToken,
}

/// The running part of one call.
pub type HandlerFuture = BoxFuture<'static, Result<Value, ApiError>>;

/// The params did not fit the operation's type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidParams;

/// One operation: decodes the params, then returns the call to run.
pub type Handler =
    Arc<dyn Fn(Ctx, Option<Value>) -> Result<HandlerFuture, InvalidParams> + Send + Sync>;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum RegisterError {
    #[error("Duplicate handler for operation {0}")]
    Duplicate(&'static str),
}

/// Where each owner registers its handlers, one per operation.
pub trait OperationRegistry: Send {
    fn add(&mut self, method: &'static str, handler: Handler) -> Result<(), RegisterError>;
}

/// Typed registration on any [`OperationRegistry`].
pub trait Register: OperationRegistry {
    /// Registers the handler of `O` with its params and result types.
    fn handle<O, F, Fut>(&mut self, handler: F) -> Result<(), RegisterError>
    where
        O: Operation,
        O::Params: Send + 'static,
        O::Result: Send + 'static,
        F: Fn(Ctx, O::Params) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<O::Result, ApiError>> + Send + 'static,
    {
        self.add(
            O::METHOD,
            Arc::new(move |ctx, params| {
                let params =
                    serde_json::from_value(read_params::<O>(params)?).map_err(|_| InvalidParams)?;
                let call = handler(ctx, params);
                Ok(async move {
                    let result = call.await?;
                    serde_json::to_value(result)
                        .map_err(|error| ApiError::internal(error.to_string()))
                }
                .boxed())
            }),
        )
    }
}

impl<R: OperationRegistry + ?Sized> Register for R {}

/// Params are untrusted: they are read as the operation's schema says, with
/// defaults filled in and unknown members dropped or refused. Handlers that
/// register through [`OperationRegistry::add`] read them here too.
pub fn read_params<O: Operation>(params: Option<Value>) -> Result<Value, InvalidParams>
where
    O::Params: Contract,
{
    let optional = nerve_contracts::OPERATIONS
        .iter()
        .any(|spec| spec.method == O::METHOD && spec.params_optional);
    match params {
        Some(value) => nerve_contracts::normalize::<O::Params>(&value).map_err(|_| InvalidParams),
        // An optional params schema takes `undefined`: the empty params.
        None if optional => Ok(Value::Object(Map::new())),
        None => Err(InvalidParams),
    }
}

/// The sequenced events of the conversations, behind the engine's storage.
#[async_trait]
pub trait StreamSource: Send + Sync {
    /// The latest sequence number of a stream (0 when empty), or `None` when
    /// there is no such stream.
    async fn bounds(&self, stream: &str) -> Result<Option<u64>, ApiError>;

    /// Events after `after_seq` in order: at most `max_events`, and no more
    /// than the source's byte cap (always at least one). Each `data` is the
    /// stored value, forwarded as it is.
    async fn read(
        &self,
        stream: &str,
        after_seq: u64,
        max_events: u64,
    ) -> Result<Vec<EventEnvelope>, ApiError>;
}

#[cfg(test)]
#[path = "tests/ports.rs"]
mod tests;
