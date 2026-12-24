//! The traits `nerve-pi` calls. `nerve-server` holds the adapters.

use std::future::Future;
use std::pin::Pin;

pub type PortFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A failure of the secret store, or a secret that must exist and does not.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct SecretError(pub String);

/// The named secrets that `providers.json` headers refer to.
pub trait HeaderSecrets: Send + Sync {
    fn get<'a>(&'a self, name: &'a str) -> PortFuture<'a, Result<Option<String>, SecretError>>;
}

/// The stored credential of a provider pi does not know: its API key, or the access token.
pub trait ProviderKeys: Send + Sync {
    fn stored<'a>(
        &'a self,
        provider: &'a str,
    ) -> PortFuture<'a, Result<Option<String>, SecretError>>;
}

/// Publishes one client notice; the server's `NoticeSink`.
pub trait Notices: Send + Sync {
    fn publish<'a>(&'a self, kind: &'a str, data: serde_json::Value) -> PortFuture<'a, ()>;
}
