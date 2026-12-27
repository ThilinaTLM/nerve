//! The image generation backends behind `ctx.models.image`: the choice of provider and
//! model, checked before any network call. Port of `domains/image-generation`. One provider:
//! OpenAI Codex, over the user's ChatGPT sign-in.

mod openai_codex;

use crate::host::{ExtensionError, ImageRequest, ImageResponse, Selection};
use async_trait::async_trait;
use nerve_contracts::ExtensionsGetResultImageModelsItem;
use nerve_net::NetworkSettings;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// The ChatGPT sign-in of the OpenAI Codex provider, which the model credentials own.
#[async_trait]
pub trait CodexAuth: Send + Sync {
    /// Whether the stored credential is a sign-in; reads only.
    async fn signed_in(&self) -> bool;
    /// The access token, refreshed when due; `None` without one.
    async fn access_token(&self, cancel: &CancellationToken) -> Result<Option<String>, String>;
}

pub struct ImageGeneration {
    auth: Arc<dyn CodexAuth>,
    network: NetworkSettings,
}

impl ImageGeneration {
    pub fn new(auth: Arc<dyn CodexAuth>, network: NetworkSettings) -> Self {
        Self { auth, network }
    }

    pub async fn generate(
        &self,
        request: ImageRequest,
        cancel: &CancellationToken,
    ) -> Result<ImageResponse, ExtensionError> {
        let Selection {
            provider, model_id, ..
        } = &request.model;
        if provider != openai_codex::PROVIDER {
            return Err(ExtensionError::bad(format!(
                "Unknown image provider \"{provider}\"; valid: {}.",
                openai_codex::PROVIDER
            )));
        }
        if !known(model_id) {
            let valid: Vec<&str> = openai_codex::MODELS.iter().map(|(id, _)| *id).collect();
            return Err(ExtensionError::bad(format!(
                "Unknown image model \"{model_id}\" for provider {provider}; valid: {}.",
                valid.join(", ")
            )));
        }
        let options = openai_codex::options(&request)?;
        openai_codex::generate(self.auth.as_ref(), &self.network, &request, options, cancel).await
    }

    pub async fn ready(&self, model: &Selection) -> bool {
        model.provider == openai_codex::PROVIDER
            && known(&model.model_id)
            && self.auth.signed_in().await
    }

    /// The models the settings page offers.
    pub async fn list_models(&self) -> Vec<ExtensionsGetResultImageModelsItem> {
        let ready = self.auth.signed_in().await;
        openai_codex::MODELS
            .iter()
            .map(|(model_id, label)| ExtensionsGetResultImageModelsItem {
                provider: openai_codex::PROVIDER.to_owned(),
                model_id: (*model_id).to_owned(),
                label: (*label).to_owned(),
                ready,
            })
            .collect()
    }
}

fn known(model_id: &str) -> bool {
    openai_codex::MODELS.iter().any(|(id, _)| *id == model_id)
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
