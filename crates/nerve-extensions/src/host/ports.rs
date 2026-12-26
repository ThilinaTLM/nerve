//! What extension code reaches outside this crate. `nerve-server` implements the traits.

use super::error::ExtensionError;
use super::store::ExtensionStore;
use async_trait::async_trait;
use nerve_contracts::AccountKind;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// The account setting a lookup is made for.
#[derive(Clone, Copy, Debug)]
pub struct AccountSelection<'a> {
    pub extension_id: &'a str,
    pub field: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialState {
    Ready,
    NeedsSignIn,
    Failed,
    Unavailable,
}

/// The body of the request a credential is applied to.
#[derive(Clone, Debug, Default)]
pub struct RequestBody {
    pub bytes: Arc<Vec<u8>>,
    /// A multipart form, which credential code may read only up to a size cap.
    pub streamed: bool,
}

#[derive(Clone, Debug)]
pub struct ApplyInput {
    pub method: String,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub body: Option<RequestBody>,
}

#[derive(Clone, Debug)]
pub enum Application {
    Applied {
        headers: BTreeMap<String, String>,
        query: BTreeMap<String, String>,
    },
    Refused(CredentialState),
    /// The sign-in service could not be reached to refresh.
    Unreachable,
}

#[async_trait]
pub trait ExtensionAccounts: Send + Sync {
    /// `{ id, name, kind, fields }`.
    async fn get(&self, kind: &str, id: &str, selection: AccountSelection<'_>) -> Option<Value>;
    async fn state(&self, kind: &str, id: &str) -> CredentialState;
    /// Why the account needs a sign-in.
    async fn problem(&self, kind: &str, id: &str) -> Option<String>;
    async fn apply(
        &self,
        kind: &str,
        id: &str,
        request: ApplyInput,
    ) -> Result<Application, ExtensionError>;
    /// Whether a rejected request is worth sending again with a refreshed credential.
    async fn refresh_after_rejection(&self, kind: &str, id: &str, started_at_ms: i64) -> bool;
    /// Every kind of a platform, whichever extension defines it.
    fn platform_kinds(&self, platform: &str) -> Vec<AccountKind>;
}

/// A model the user chose: `{ provider, modelId, reasoningLevel? }`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub provider: String,
    pub model_id: String,
    pub reasoning_level: Option<String>,
}

pub struct ImageRequest {
    pub model: Selection,
    pub prompt: String,
    /// Bytes and media type of each input image.
    pub inputs: Vec<(Vec<u8>, &'static str)>,
    pub size: Option<String>,
    pub quality: Option<String>,
    pub background: Option<String>,
}

pub struct GeneratedImage {
    pub data: Vec<u8>,
    pub revised_prompt: Option<String>,
}

pub struct ImageResponse {
    /// The model that answered, as the script gets it.
    pub model: Value,
    pub images: Vec<GeneratedImage>,
}

/// Streamed text of a model call: `thinking` or `text`, and the delta.
pub type Deltas = Arc<dyn Fn(&str, &str) + Send + Sync>;

#[async_trait]
pub trait ExtensionModels: Send + Sync {
    async fn generate_image(
        &self,
        request: ImageRequest,
        cancel: &CancellationToken,
    ) -> Result<ImageResponse, ExtensionError>;
    async fn image_ready(&self, model: &Selection) -> bool;
    /// `VisionResult`.
    async fn explain_image(
        &self,
        model: Selection,
        image: Vec<u8>,
        prompt: Option<String>,
        deltas: Deltas,
        cancel: &CancellationToken,
    ) -> Result<Value, ExtensionError>;
    async fn vision_ready(&self, model: &Selection) -> bool;
    /// `TextResult`.
    async fn complete_text(
        &self,
        model: Selection,
        system: Option<String>,
        prompt: String,
        max_tokens: Option<u64>,
        deltas: Deltas,
        cancel: &CancellationToken,
    ) -> Result<Value, ExtensionError>;
    async fn text_ready(&self, model: &Selection) -> bool;
    async fn default_model(&self) -> Option<Value>;
}

pub type SettingsReader = Arc<dyn Fn(&str) -> Map<String, Value> + Send + Sync>;

/// What the host of one project gives extension code.
#[derive(Clone)]
pub struct HostPorts {
    /// The effective settings of an extension.
    pub settings: SettingsReader,
    pub accounts: Arc<dyn ExtensionAccounts>,
    pub models: Option<Arc<dyn ExtensionModels>>,
    /// The store and the project it is opened for; `None` without a project.
    pub store: Option<(Arc<ExtensionStore>, String)>,
}
