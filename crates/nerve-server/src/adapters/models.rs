//! The engine's `Models` over `nerve-pi`, and the secrets it asks for.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use nerve_contracts::ModelSelection;
use nerve_core::ports::{
    Completion, ModelRequest, Models, PortError, PortResult, ResolvedModel, StreamEvent, StreamSink,
};
use nerve_pi::images::ImagePreparer;
use nerve_pi::ports::{HeaderSecrets, PortFuture, ProviderKeys, SecretError};
use nerve_pi::sidecar::protocol::{StreamEvent as PiEvent, StreamOptions};
use nerve_storage::secrets::SecretStore;
use serde_json::{Map, Value, json};
use tokio::sync::OnceCell;
use tokio_util::sync::CancellationToken;

use crate::adapters::accounts::ProviderSettings;

/// The stored secrets `providers.json` and custom providers name.
#[derive(Clone)]
pub struct Secrets(pub SecretStore);

impl Secrets {
    async fn read(&self, name: &str) -> Result<Option<String>, SecretError> {
        self.0
            .get(name)
            .await
            .map_err(|error| SecretError(error.to_string()))
    }
}

impl HeaderSecrets for Secrets {
    fn get<'a>(&'a self, name: &'a str) -> PortFuture<'a, Result<Option<String>, SecretError>> {
        Box::pin(self.read(name))
    }
}

impl ProviderKeys for Secrets {
    fn stored<'a>(
        &'a self,
        provider: &'a str,
    ) -> PortFuture<'a, Result<Option<String>, SecretError>> {
        Box::pin(async move { self.read(&format!("provider:{provider}:apiKey")).await })
    }
}

/// The sidecar's models with their catalog, which is loaded once, before the
/// first use of it.
#[derive(Clone)]
pub struct Catalogue {
    pub models: Arc<nerve_pi::models::Models>,
    catalog: Arc<nerve_pi::catalog::Catalog>,
    loaded: Arc<OnceCell<()>>,
}

impl Catalogue {
    pub fn new(models: nerve_pi::models::Models, catalog: Arc<nerve_pi::catalog::Catalog>) -> Self {
        Catalogue {
            catalog,
            models: Arc::new(models),
            loaded: Arc::default(),
        }
    }

    /// The models a user can pick, with the custom ones of `providers.json` but
    /// without their secrets. Memory only.
    pub fn listed(&self, providers: &Value) -> Vec<nerve_pi::catalog::ListedModel> {
        let custom = nerve_pi::catalog::literal_entries(providers);
        self.catalog.snapshot().list(&custom)
    }

    pub async fn ready(&self) -> Result<(), String> {
        self.loaded
            .get_or_try_init(|| async { self.models.load_catalog().await })
            .await
            .map(drop)
            .map_err(|error| error.to_string())
    }
}

pub struct PiModels {
    /// Keeps what it has prepared, so history is not processed again on every turn.
    images: ImagePreparer,
    catalogue: Catalogue,
    providers: Arc<ProviderSettings>,
}

impl PiModels {
    pub fn new(catalogue: Catalogue, providers: Arc<ProviderSettings>) -> Self {
        PiModels {
            images: ImagePreparer::default(),
            catalogue,
            providers,
        }
    }
}

fn failed(error: impl std::fmt::Display) -> PortError {
    PortError::new(error.to_string())
}

fn options(request: &ModelRequest) -> StreamOptions {
    let resolved = &request.resolved;
    StreamOptions {
        api_key: resolved.api_key.clone(),
        headers: resolved.headers.clone(),
        env: resolved.env.clone(),
        session_id: request.session_id.clone(),
        reasoning: request.reasoning.clone(),
        max_tokens: request.max_tokens,
        disable_continuation: request.disable_continuation.then_some(true),
    }
}

/// Moves the messages: `json!` would copy a context of many megabytes.
fn context(request: ModelRequest) -> Value {
    let tools = request
        .tools
        .into_iter()
        .map(|tool| {
            json!({
                "name": tool.name,
                "description": tool.description,
                "parameters": tool.parameters,
            })
        })
        .collect();
    Value::Object(Map::from_iter([
        ("systemPrompt".to_owned(), request.system_prompt.into()),
        ("messages".to_owned(), Value::Array(request.messages)),
        ("tools".to_owned(), Value::Array(tools)),
    ]))
}

#[async_trait]
impl Models for PiModels {
    async fn resolve(&self, selection: &ModelSelection) -> PortResult<ResolvedModel> {
        self.catalogue.ready().await.map_err(failed)?;
        let providers = self.providers.document();
        let resolved = self
            .catalogue
            .models
            .resolve(&selection.provider, &selection.model_id, &providers, false)
            .await
            .map_err(failed)?;
        let auth = resolved.auth.unwrap_or_default();
        Ok(ResolvedModel {
            model: resolved.model,
            api_key: auth.api_key,
            headers: auth.headers.map(|headers| {
                headers
                    .into_iter()
                    .map(|(name, value)| (name, Value::from(value)))
                    .collect()
            }),
            env: auth.env,
        })
    }

    async fn prepare_images(&self, messages: Vec<Value>, model: &Value) -> PortResult<Vec<Value>> {
        let text = |name: &str| model[name].as_str().unwrap_or_default();
        let prepared = self.images.prepare(messages, text("api"), text("id"));
        Ok(prepared.await)
    }

    async fn stream(
        &self,
        mut request: ModelRequest,
        mut sink: StreamSink,
        cancel: CancellationToken,
    ) -> PortResult<Completion> {
        let options = options(&request);
        let model = std::mem::take(&mut request.resolved.model);
        let stream = self
            .catalogue
            .models
            .stream(&model, context(request), &options, false, cancel)
            .await
            .map_err(failed)?;
        let events = stream.events();
        // The id and name of each tool call, which the sidecar sends once.
        let mut calls: HashMap<usize, (String, String)> = HashMap::new();
        while let Some(event) = events.next().await {
            match event {
                PiEvent::Start => {}
                PiEvent::TextDelta {
                    content_index,
                    delta,
                } => sink(StreamEvent::TextDelta {
                    content_index: content_index as u64,
                    delta,
                }),
                PiEvent::ThinkingDelta {
                    content_index,
                    delta,
                } => sink(StreamEvent::ThinkingDelta {
                    content_index: content_index as u64,
                    delta,
                }),
                PiEvent::ToolcallStart {
                    content_index,
                    id,
                    name,
                } => {
                    calls.insert(content_index, (id, name));
                }
                PiEvent::ToolcallDelta {
                    content_index,
                    delta,
                    id,
                    name,
                } => {
                    let call = calls.entry(content_index).or_default();
                    if let Some(id) = id {
                        call.0 = id;
                    }
                    if let Some(name) = name {
                        call.1 = name;
                    }
                    sink(StreamEvent::ToolCallDelta {
                        content_index: content_index as u64,
                        delta,
                        id: call.0.clone(),
                        name: call.1.clone(),
                    });
                }
            }
        }
        let result = stream.result().await.map_err(failed)?;
        Ok(Completion {
            message: result.message,
            context_overflow: result.classification.context_overflow,
        })
    }

    async fn retryable(&self, message: &str) -> bool {
        self.catalogue
            .models
            .retryable(message)
            .await
            .unwrap_or(false)
    }

    async fn warming_plan(&self, request: &ModelRequest) -> PortResult<Value> {
        self.catalogue
            .models
            .warming_plan(&request.resolved.model, &options(request))
            .await
            .map_err(failed)
    }

    async fn warming_evaluate(
        &self,
        model: &Value,
        prompt_tokens: u64,
        phase: &str,
    ) -> PortResult<Value> {
        self.catalogue
            .models
            .warming_evaluate(model, prompt_tokens, phase)
            .await
            .map_err(failed)
    }

    async fn warm(
        &self,
        mut request: ModelRequest,
        cancel: CancellationToken,
    ) -> PortResult<Completion> {
        let options = options(&request);
        let model = std::mem::take(&mut request.resolved.model);
        let stream = self
            .catalogue
            .models
            .stream(&model, context(request), &options, true, cancel)
            .await
            .map_err(failed)?;
        // The one token it may answer is of no use; only the usage counts.
        let result = stream.result().await.map_err(failed)?;
        Ok(Completion {
            message: result.message,
            context_overflow: result.classification.context_overflow,
        })
    }

    async fn cleanup_sessions(&self, ids: &[String]) {
        self.catalogue.models.cleanup_sessions(ids).await;
    }
}

#[cfg(test)]
#[path = "tests/models.rs"]
mod tests;
