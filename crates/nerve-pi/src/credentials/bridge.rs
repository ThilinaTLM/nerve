//! What the sidecar asks the server: `cred.*` against the store, `models.*` against the
//! cache of pi's dynamic catalogs (`pi-ai-models-store.ts`).

use super::store::CredentialStore;
use crate::effects::{AccountEffects, CredentialOwner};
use crate::sidecar::protocol::{ErrorCode, WireError};
use crate::sidecar::{HostFuture, SidecarHost};
use nerve_storage::files::{atomic_write_json, read_json};
use serde_json::{Map, Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub struct BridgeHost {
    store: Arc<CredentialStore>,
    effects: Arc<dyn AccountEffects>,
    models_path: PathBuf,
    /// Serializes the read-modify-write of the models cache.
    models: tokio::sync::Mutex<()>,
}

fn internal(error: impl std::fmt::Display) -> WireError {
    WireError {
        code: ErrorCode::Internal,
        message: error.to_string(),
    }
}

impl BridgeHost {
    /// `models_path` is `cache/pi-ai-models.json` of the home.
    pub fn new(
        store: Arc<CredentialStore>,
        models_path: PathBuf,
        effects: Arc<dyn AccountEffects>,
    ) -> BridgeHost {
        BridgeHost {
            store,
            effects,
            models_path,
            models: tokio::sync::Mutex::default(),
        }
    }

    async fn handle(
        &self,
        method: &str,
        mut params: Value,
        cancel: CancellationToken,
    ) -> Result<Value, WireError> {
        let provider = params["provider"].as_str().unwrap_or_default().to_owned();
        match method {
            "cred.read" => {
                let credential = self.store.read(&provider).await.map_err(internal)?;
                Ok(json!({ "credential": credential }))
            }
            "cred.list" => {
                let list = self.store.list().await.map_err(internal)?;
                Ok(list
                    .into_iter()
                    .map(|(provider, kind)| json!({ "provider": provider, "type": kind.name() }))
                    .collect())
            }
            "cred.lock" => {
                // Only the wait can be cancelled: a granted lease reaches the sidecar,
                // which commits it.
                let lease = tokio::select! {
                    biased;
                    () = cancel.cancelled() => return Err(WireError {
                        code: ErrorCode::Cancelled,
                        message: "The request was cancelled.".into(),
                    }),
                    lease = self.store.lease(&provider) => lease.map_err(internal)?,
                };
                Ok(json!({ "lease": lease.id, "credential": lease.credential }))
            }
            "cred.commit" => {
                let next = Some(params["credential"].take()).filter(|value| !value.is_null());
                let lease = params["lease"].as_str().unwrap_or_default();
                let refreshed = next
                    .as_ref()
                    .and_then(|next| self.store.refreshes(lease, next));
                let credential = self.store.commit(lease, next).await.map_err(internal)?;
                if let Some(provider) = refreshed {
                    let owner = CredentialOwner::Provider(&provider);
                    self.effects.credential_refreshed(owner).await;
                }
                Ok(json!({ "credential": credential }))
            }
            "cred.delete" => {
                self.store.delete(&provider).await.map_err(internal)?;
                Ok(json!({}))
            }
            "models.read" => {
                let _guard = self.models.lock().await;
                let mut catalogs = self.catalogs().await;
                Ok(json!({ "entry": catalogs.remove(&provider) }))
            }
            "models.write" | "models.delete" => {
                let _guard = self.models.lock().await;
                let mut catalogs = self.catalogs().await;
                if method == "models.write" {
                    catalogs.insert(provider, params["entry"].take());
                } else {
                    catalogs.shift_remove(&provider);
                }
                atomic_write_json(&self.models_path, &catalogs, Some(0o600))
                    .await
                    .map_err(internal)?;
                Ok(json!({}))
            }
            _ => Err(WireError {
                code: ErrorCode::Unsupported,
                message: format!("Unsupported request: {method}"),
            }),
        }
    }

    /// A cache: a damaged file reads as empty.
    async fn catalogs(&self) -> Map<String, Value> {
        match read_json::<Value>(&self.models_path).await {
            Ok(Some(Value::Object(catalogs))) => catalogs,
            _ => Map::new(),
        }
    }
}

impl SidecarHost for BridgeHost {
    fn request(&self, method: String, params: Value, cancel: CancellationToken) -> HostFuture<'_> {
        Box::pin(async move { self.handle(&method, params, cancel).await })
    }

    fn exited(&self) {
        self.store.release_all();
    }

    fn lease_age(&self) -> Option<Duration> {
        self.store.oldest_lease()
    }
}

#[cfg(test)]
#[path = "tests/bridge.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/refresh.rs"]
mod refresh_tests;
