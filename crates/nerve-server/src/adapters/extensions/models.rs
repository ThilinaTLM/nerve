//! The model calls of extension code (`ctx.models`), over the model hosts of `nerve-pi`.
//! Port of `core-host/{model-hosts,text-models,vision-models}.ts`. Image generation is
//! `nerve_extensions::imagegen`, over the model credentials.

use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use nerve_config::agent::resources::Layers;
use nerve_config::agent::service::AgentService;
use nerve_extensions::imagegen::{CodexAuth, ImageGeneration};
use nerve_extensions::host::{
    Deltas, ErrorCode, ExtensionError, ExtensionModels, ImageRequest, ImageResponse, Selection,
};
use nerve_pi::credentials::{CredentialStore, CredentialType, ProviderCredentials};
use nerve_pi::hosts::{
    CurrentProviders, HostAnswer, HostError, HostModel, ModelHosts, TextRequest, VisionRequest,
};
use nerve_pi::images::ImagePreparer;
use nerve_pi::ports::PortFuture;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::adapters::accounts::ProviderSettings;
use crate::adapters::models::Catalogue;

struct Providers(Arc<ProviderSettings>);

impl CurrentProviders for Providers {
    fn providers(&self) -> PortFuture<'_, Value> {
        Box::pin(async { self.0.document() })
    }
}

/// The ChatGPT sign-in image generation uses.
pub struct CodexSignIn {
    pub store: Arc<CredentialStore>,
    pub credentials: Arc<ProviderCredentials>,
}

#[async_trait]
impl CodexAuth for CodexSignIn {
    async fn signed_in(&self) -> bool {
        let stored = self.store.list().await.unwrap_or_default();
        stored
            .iter()
            .any(|(provider, kind)| provider == "openai-codex" && *kind == CredentialType::Oauth)
    }

    async fn access_token(&self, cancel: &CancellationToken) -> Result<Option<String>, String> {
        let access = self.credentials.openai_codex(cancel.clone()).await;
        let access = access.map_err(|error| error.to_string())?;
        Ok(access.map(|access| access.access_token))
    }
}

/// What the model calls of every project share.
pub struct ModelSources {
    hosts: ModelHosts,
    catalogue: Catalogue,
    agents: AgentService,
    /// Set once the model credentials are built.
    pub(super) images: OnceLock<ImageGeneration>,
}

impl ModelSources {
    pub fn new(
        catalogue: Catalogue,
        providers: Arc<ProviderSettings>,
        agents: AgentService,
    ) -> Self {
        let hosts = ModelHosts::new(
            (*catalogue.models).clone(),
            Arc::new(Providers(providers)),
            Arc::new(ImagePreparer::default()),
        );
        Self {
            hosts,
            catalogue,
            agents,
            images: OnceLock::new(),
        }
    }
}

/// The model calls of one project.
pub struct ProjectModels {
    pub sources: Arc<ModelSources>,
    pub project_id: String,
}

fn model(selection: Selection) -> HostModel {
    HostModel {
        provider: selection.provider,
        model_id: selection.model_id,
        reasoning_level: selection.reasoning_level,
    }
}

fn selected(selection: &Selection) -> HostModel {
    model(selection.clone())
}

fn refused(error: HostError) -> ExtensionError {
    ExtensionError {
        code: ErrorCode::parse(error.code),
        message: error.message,
        fix: error.fix.map(str::to_owned),
    }
}

/// `TextResult` and `VisionResult`.
fn answer(answer: HostAnswer) -> Value {
    json!({ "text": answer.text, "model": answer.model })
}

impl ProjectModels {
    async fn hosts(&self) -> Result<&ModelHosts, ExtensionError> {
        self.sources
            .catalogue
            .ready()
            .await
            .map_err(|error| ExtensionError::new(ErrorCode::ServerError, error))?;
        Ok(&self.sources.hosts)
    }
}

#[async_trait]
impl ExtensionModels for ProjectModels {
    async fn generate_image(
        &self,
        request: ImageRequest,
        cancel: &CancellationToken,
    ) -> Result<ImageResponse, ExtensionError> {
        match self.sources.images.get() {
            Some(images) => images.generate(request, cancel).await,
            None => Err(ExtensionError::plain("Image generation is not ready yet.")),
        }
    }

    async fn image_ready(&self, model: &Selection) -> bool {
        match self.sources.images.get() {
            Some(images) => images.ready(model).await,
            None => false,
        }
    }

    async fn explain_image(
        &self,
        selection: Selection,
        image: Vec<u8>,
        prompt: Option<String>,
        deltas: Deltas,
        cancel: &CancellationToken,
    ) -> Result<Value, ExtensionError> {
        let on_delta = |kind: &'static str, delta: &str| deltas(kind, delta);
        let request = VisionRequest {
            model: model(selection),
            image,
            prompt,
            on_delta: Some(&on_delta),
            cancel: cancel.clone(),
        };
        let hosts = self.hosts().await?;
        hosts.explain(request).await.map(answer).map_err(refused)
    }

    async fn vision_ready(&self, model: &Selection) -> bool {
        match self.hosts().await {
            Ok(hosts) => hosts.vision_ready(&selected(model)).await,
            Err(_) => false,
        }
    }

    async fn complete_text(
        &self,
        selection: Selection,
        system: Option<String>,
        prompt: String,
        max_tokens: Option<u64>,
        deltas: Deltas,
        cancel: &CancellationToken,
    ) -> Result<Value, ExtensionError> {
        let on_delta = |kind: &'static str, delta: &str| deltas(kind, delta);
        let request = TextRequest {
            model: model(selection),
            system,
            prompt,
            max_tokens,
            on_delta: Some(&on_delta),
            cancel: cancel.clone(),
        };
        let hosts = self.hosts().await?;
        hosts.complete(request).await.map(answer).map_err(refused)
    }

    async fn text_ready(&self, model: &Selection) -> bool {
        match self.hosts().await {
            Ok(hosts) => hosts.text_ready(&selected(model)).await,
            Err(_) => false,
        }
    }

    /// What a new conversation of the project starts with.
    async fn default_model(&self) -> Option<Value> {
        let captured = self.sources.agents.capture_defaults(&self.project_id);
        let defaults = captured
            .await
            .inspect_err(|error| tracing::warn!(%error, "the default model cannot be read"))
            .ok()?;
        let layers = Layers {
            user: Some(&defaults.user),
            project: Some(&defaults.project),
            ..Layers::default()
        };
        let settings = defaults.snapshot.resolve(layers).ok()?.settings;
        let (selection, level) = (&settings["model"], &settings["reasoningLevel"]);
        if selection.is_null() || level.is_null() {
            return None;
        }
        Some(json!({
            "provider": selection["provider"],
            "modelId": selection["modelId"],
            "reasoningLevel": level,
        }))
    }
}
