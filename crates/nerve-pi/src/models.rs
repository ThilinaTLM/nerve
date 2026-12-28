//! The `Models` handle: resolve a selection to a model and its request auth, stream,
//! classify, cache warming and session cleanup. pi-ai does the work in the sidecar.
//!
//! Port of `core-host/model.adapter.ts` and `AuthManager.requestAuthForPiModel`.

use crate::catalog::{Catalog, Snapshot, custom_entry};
use crate::ports::{HeaderSecrets, ProviderKeys, SecretError};
use crate::sidecar::protocol::{RequestAuth, StreamOptions, StreamResult};
use crate::sidecar::{Call, CallError, EventStream, Sidecar};
use serde_json::{Value, json};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

const FAUX_PROVIDER: &str = "nerve-faux";

#[derive(Debug, thiserror::Error)]
pub enum ResolveError {
    #[error("Model unavailable: {provider}/{model_id}")]
    Unavailable { provider: String, model_id: String },
    #[error(transparent)]
    Secret(#[from] SecretError),
    #[error(transparent)]
    Runtime(#[from] CallError),
}

/// A model with the credentials of one request. `model` already has the auth `baseUrl`.
#[derive(Debug, Clone, Default)]
pub struct ResolvedModel {
    pub model: Value,
    pub auth: Option<RequestAuth>,
}

/// One running request. Dropping it cancels the request.
pub struct ModelStream {
    call: Call,
}

impl ModelStream {
    pub fn events(&self) -> EventStream {
        self.call.events()
    }

    /// The final message and its classification. Provider failures are a message with
    /// `stopReason` `error`, not an `Err`.
    pub async fn result(self) -> Result<StreamResult, CallError> {
        parse(self.call.result().await?)
    }
}

fn parse<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, CallError> {
    serde_json::from_value(value).map_err(|error| CallError::Protocol(error.to_string()))
}

#[derive(Clone)]
pub struct Models {
    sidecar: Arc<Sidecar>,
    catalog: Arc<Catalog>,
    secrets: Arc<dyn HeaderSecrets>,
    keys: Arc<dyn ProviderKeys>,
}

impl Models {
    pub fn new(
        sidecar: Arc<Sidecar>,
        catalog: Arc<Catalog>,
        secrets: Arc<dyn HeaderSecrets>,
        keys: Arc<dyn ProviderKeys>,
    ) -> Models {
        Models {
            sidecar,
            catalog,
            secrets,
            keys,
        }
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    /// Publishes the sidecar's current catalog. Call at start and after a sign-in.
    pub async fn load_catalog(&self) -> Result<(), CallError> {
        let result = self.call("catalog.get", json!({})).await?;
        self.catalog.publish(Snapshot::parse(&result));
        Ok(())
    }

    /// `config` is `providers.json` with defaults applied. A `captured` one is what a turn
    /// was started with: a header credential that is gone then fails the request instead of
    /// being left out.
    pub async fn resolve(
        &self,
        provider: &str,
        model_id: &str,
        config: &Value,
        captured: bool,
    ) -> Result<ResolvedModel, ResolveError> {
        let selected = config["models"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|entry| entry["provider"] == provider && entry["modelId"] == model_id);
        let custom = match selected {
            Some(entry) => {
                vec![custom_entry(config, entry, Some(&*self.secrets), captured).await?]
            }
            None => Vec::new(),
        };
        let snapshot = self.catalog.snapshot();
        let mut model = snapshot
            .resolve(provider, model_id, &custom)
            .filter(|model| model["provider"] == provider && model["id"] == model_id)
            .ok_or_else(|| ResolveError::Unavailable {
                provider: provider.to_owned(),
                model_id: model_id.to_owned(),
            })?;
        let auth = self.request_auth(&snapshot, &model).await?;
        if let Some(base_url) = auth.as_ref().and_then(|auth| auth.base_url.as_deref())
            && !base_url.is_empty()
        {
            model["baseUrl"] = base_url.into();
        }
        Ok(ResolvedModel { model, auth })
    }

    /// pi resolves the auth of built-in providers; a custom provider has only its stored
    /// key.
    async fn request_auth(
        &self,
        snapshot: &Snapshot,
        model: &Value,
    ) -> Result<Option<RequestAuth>, ResolveError> {
        let provider = model["provider"].as_str().unwrap_or_default();
        if provider == FAUX_PROVIDER {
            return Ok(None);
        }
        if snapshot.is_builtin_provider(provider) {
            let result = self.call("auth.resolve", json!({ "model": model })).await?;
            return Ok(parse(result)?);
        }
        let key = self.keys.stored(provider).await?;
        Ok(key.filter(|key| !key.is_empty()).map(|key| RequestAuth {
            api_key: Some(key),
            ..RequestAuth::default()
        }))
    }

    /// Takes the context, which can be many megabytes, so that it is not copied.
    /// `warm` replays a request to keep the provider's prompt cache.
    pub async fn stream(
        &self,
        model: &Value,
        context: Value,
        options: &StreamOptions,
        warm: bool,
        cancel: CancellationToken,
    ) -> Result<ModelStream, CallError> {
        let mut params = json!({ "model": model, "context": null, "options": options });
        params["context"] = context;
        if warm {
            params["mode"] = "warm".into();
        }
        let call = self.sidecar.stream("stream", params, cancel).await?;
        Ok(ModelStream { call })
    }

    /// Whether the text of a thrown error is worth another attempt.
    pub async fn retryable(&self, message: &str) -> Result<bool, CallError> {
        let result = self
            .call("errors.classify", json!({ "message": message }))
            .await?;
        Ok(result["retryable"] == true)
    }

    pub async fn warming_plan(
        &self,
        model: &Value,
        options: &StreamOptions,
    ) -> Result<Value, CallError> {
        let params = json!({ "model": model, "options": options });
        self.call("warming.plan", params).await
    }

    pub async fn warming_evaluate(
        &self,
        model: &Value,
        prompt_tokens: u64,
        phase: &str,
    ) -> Result<Value, CallError> {
        let params = json!({ "model": model, "promptTokens": prompt_tokens, "phase": phase });
        self.call("warming.evaluate", params).await
    }

    /// The dev and end-to-end scripted provider; only with test providers on. `params` is
    /// `{ provider?, model?, steps }`; returns the model.
    pub async fn register_scripted(&self, params: Value) -> Result<Value, CallError> {
        let mut result = self.call("test.scripted.register", params).await?;
        Ok(result["model"].take())
    }

    /// Frees provider state of ended conversations. Best effort.
    pub async fn cleanup_sessions(&self, ids: &[String]) {
        let params = json!({ "sessionIds": ids });
        if let Err(error) = self.call("session.cleanup", params).await {
            tracing::debug!("Could not clean up model sessions: {error}");
        }
    }

    async fn call(&self, method: &str, params: Value) -> Result<Value, CallError> {
        self.sidecar
            .call(method, params, CancellationToken::new())
            .await
    }
}

#[cfg(test)]
#[path = "tests/models.rs"]
mod tests;
