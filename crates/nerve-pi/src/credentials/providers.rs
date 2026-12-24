//! The provider list of Settings and the client-facing credential changes.
//!
//! Port of `domains/auth/auth-manager.ts` and `chatgpt-oauth.ts`.

use super::store::{CredentialStore, CredentialType};
use crate::catalog::{BuiltinProvider, Catalog, Snapshot};
use crate::effects::AccountEffects;
use crate::ports::SecretError;
use crate::sidecar::frame::Binary;
use crate::sidecar::{CallError, Sidecar};
use nerve_compat::{base64, order, text};
use nerve_storage::secrets::SecretStore;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

const DEVICE_ID: &str = "installation:deviceId";
const OPENAI_WARNING: &str = "Voice input and image generation aren\u{2019}t supported. Use the OpenAI Codex option instead.";
const ANTHROPIC_WARNING: &str =
    "Anthropic subscription auth may use paid extra usage outside normal Claude plan limits.";

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error(transparent)]
    Secret(#[from] SecretError),
    #[error(transparent)]
    Runtime(#[from] CallError),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderMetadata {
    pub provider: String,
    pub display_name: String,
    pub supports_api_key: bool,
    #[serde(rename = "supportsOAuth")]
    pub supports_oauth: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oauth_name: Option<String>,
    pub configured: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credential_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub env_var: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<&'static str>,
}

/// The token of the ChatGPT (`openai-codex`) sign-in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodexAccess {
    pub access_token: String,
    pub account_id: Option<String>,
}

/// The variable pi reads the API key of a provider from, as Settings names it.
pub fn env_var_name(provider: &str) -> String {
    let known = match provider {
        "anthropic" => "ANTHROPIC_API_KEY",
        "google" => "GEMINI_API_KEY",
        "groq" => "GROQ_API_KEY",
        "openai" => "OPENAI_API_KEY",
        "openrouter" => "OPENROUTER_API_KEY",
        "radius" => "RADIUS_API_KEY",
        "xai" => "XAI_API_KEY",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_owned();
    }
    // One `_` per UTF-16 unit, as the JavaScript expression replaces.
    let name: String = provider
        .encode_utf16()
        .map(|unit| match char::from_u32(unit.into()) {
            Some(c) if c.is_ascii_alphanumeric() => c.to_ascii_uppercase(),
            _ => '_',
        })
        .collect();
    format!("{name}_API_KEY")
}

pub fn chatgpt_account_id(access_token: &str) -> Option<String> {
    let payload = access_token.split('.').nth(1)?;
    let bytes = base64::decode(payload);
    let claims: Value = serde_json::from_str(&text::decode_utf8(&bytes)).ok()?;
    let id = claims["https://api.openai.com/auth"]["chatgpt_account_id"].as_str()?;
    (!id.is_empty()).then(|| id.to_owned())
}

/// The union of built-in providers, custom ones and stored credentials, without those that
/// take neither a key nor a sign-in. `named` have a secret, `stored` a usable one, and
/// `checked` is what the sidecar finds configured.
fn list(
    builtin: &[BuiltinProvider],
    custom: &BTreeMap<String, String>,
    named: &[String],
    stored: &HashMap<String, CredentialType>,
    checked: &HashMap<String, String>,
) -> Vec<ProviderMetadata> {
    let ids: BTreeSet<&str> = builtin
        .iter()
        .map(|provider| provider.id.as_str())
        .chain(custom.keys().map(String::as_str))
        .chain(named.iter().map(String::as_str))
        .collect();
    let mut ids: Vec<&str> = ids.into_iter().collect();
    ids.sort_by(|a, b| order::compare_code_units(a, b));
    ids.into_iter()
        .filter_map(|id| {
            let provider = builtin.iter().find(|provider| provider.id == id);
            let supports_api_key = provider.is_none_or(|provider| provider.supports_api_key);
            let oauth_name = provider.and_then(|provider| provider.oauth_name.clone());
            let supports_oauth = oauth_name.is_some();
            if !supports_api_key && !supports_oauth {
                return None;
            }
            let stored = stored.get(id).map(|kind| kind.name());
            let credential_type = stored.or_else(|| checked.get(id).map(String::as_str));
            let display_name = provider
                .map(|provider| &provider.name)
                .or_else(|| custom.get(id))
                .map_or(id, String::as_str);
            Some(ProviderMetadata {
                provider: id.to_owned(),
                display_name: display_name.to_owned(),
                supports_api_key,
                supports_oauth,
                oauth_name,
                configured: stored.is_some() || checked.contains_key(id),
                credential_type: credential_type.map(str::to_owned),
                env_var: supports_api_key.then(|| env_var_name(id)),
                warning: match id {
                    "openai" => Some(OPENAI_WARNING),
                    "anthropic" if stored == Some("oauth") => Some(ANTHROPIC_WARNING),
                    _ => None,
                },
            })
        })
        .collect()
}

/// A recording to transcribe; the caller owns the URL, the form fields and the meaning of
/// the response.
pub struct Transcription {
    pub url: String,
    pub access_token: String,
    pub account_id: String,
    pub fields: Vec<(String, String)>,
    pub file_name: String,
    pub mime_type: String,
    pub audio: Vec<u8>,
}

/// Any HTTP status.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptionResponse {
    pub status: u16,
    pub status_text: String,
    pub body: String,
}

pub(crate) async fn transcribe(
    sidecar: &Sidecar,
    request: Transcription,
    cancel: CancellationToken,
) -> Result<TranscriptionResponse, CallError> {
    let params = json!({
        "url": request.url,
        "accessToken": request.access_token,
        "accountId": request.account_id,
        "fields": request.fields,
        "fileName": request.file_name,
        "mimeType": request.mime_type,
        "audio": null,
    });
    let audio = [Binary::new(["p", "audio"], request.audio)];
    let result = sidecar
        .call_with_binaries("chatgpt.transcribe", params, &audio, cancel)
        .await?;
    serde_json::from_value(result).map_err(|error| CallError::Protocol(error.to_string()))
}

pub struct ProviderCredentials {
    store: Arc<CredentialStore>,
    secrets: SecretStore,
    sidecar: Arc<Sidecar>,
    catalog: Arc<Catalog>,
    effects: Arc<dyn AccountEffects>,
}

impl ProviderCredentials {
    pub fn new(
        store: Arc<CredentialStore>,
        secrets: SecretStore,
        sidecar: Arc<Sidecar>,
        catalog: Arc<Catalog>,
        effects: Arc<dyn AccountEffects>,
    ) -> ProviderCredentials {
        ProviderCredentials {
            store,
            secrets,
            sidecar,
            catalog,
            effects,
        }
    }

    /// `custom_names` are the display names of the custom providers. Checking never
    /// refreshes a token.
    pub async fn list(
        &self,
        custom_names: &BTreeMap<String, String>,
    ) -> Result<Vec<ProviderMetadata>, ProviderError> {
        let mut named = Vec::new();
        let mut stored = HashMap::new();
        for (provider, _) in self.store.list().await? {
            // An invalid sign-in or an empty key is not a credential.
            if let Some(credential) = self.store.read(&provider).await? {
                let kind = if credential["type"] == "oauth" {
                    CredentialType::Oauth
                } else {
                    CredentialType::ApiKey
                };
                stored.insert(provider.clone(), kind);
            }
            named.push(provider);
        }
        let checks = self.call("auth.check", json!({})).await?;
        let checked = checks
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|check| {
                let provider = check["provider"].as_str()?;
                let kind = check["type"].as_str().unwrap_or_default();
                Some((provider.to_owned(), kind.to_owned()))
            })
            .collect();
        let snapshot = self.catalog.snapshot();
        let builtin = snapshot.providers();
        Ok(list(builtin, custom_names, &named, &stored, &checked))
    }

    pub async fn set_api_key(&self, provider: &str, key: &str) -> Result<(), SecretError> {
        self.store.set_api_key(provider, key).await?;
        self.changed(provider).await;
        Ok(())
    }

    /// Deletes the key or signs out.
    pub async fn delete(&self, provider: &str) -> Result<(), SecretError> {
        self.store.delete(provider).await?;
        self.changed(provider).await;
        Ok(())
    }

    /// Removes the stored credentials of a custom provider that was deleted; the deletion
    /// of the provider is what gets announced.
    pub async fn forget(&self, provider: &str) -> Result<(), SecretError> {
        self.store.delete(provider).await?;
        self.catalog.bump();
        Ok(())
    }

    async fn changed(&self, provider: &str) {
        self.catalog.bump();
        self.effects.provider_credentials_changed(provider).await;
    }

    /// ChatGPT's dictation request, sent by the sidecar. It reads and refreshes no
    /// credential and does not retry.
    pub async fn transcribe(
        &self,
        request: Transcription,
        cancel: CancellationToken,
    ) -> Result<TranscriptionResponse, CallError> {
        transcribe(&self.sidecar, request, cancel).await
    }

    /// The UUID of this installation that some sign-ins require, created once.
    pub async fn device_id(&self) -> Result<String, SecretError> {
        let failed = |error: nerve_storage::secrets::SecretError| SecretError(error.to_string());
        if let Some(id) = self.secrets.get(DEVICE_ID).await.map_err(failed)?
            && !id.is_empty()
        {
            return Ok(id);
        }
        let id = uuid::Uuid::new_v4().to_string();
        self.secrets.set(DEVICE_ID, &id).await.map_err(failed)?;
        Ok(id)
    }

    /// pi's `getAuth(provider).apiKey`: the stored key or token, refreshed when due, else
    /// the environment's.
    pub(crate) async fn api_key(
        &self,
        provider: &str,
        cancel: CancellationToken,
    ) -> Result<Option<String>, CallError> {
        let params = json!({ "provider": provider });
        let result = self.sidecar.call("auth.apiKey", params, cancel).await?;
        let key = result["apiKey"].as_str().filter(|key| !key.is_empty());
        Ok(key.map(str::to_owned))
    }

    /// `None` without a ChatGPT sign-in. May refresh the token.
    pub async fn openai_codex(
        &self,
        cancel: CancellationToken,
    ) -> Result<Option<CodexAccess>, CallError> {
        let token = self.api_key("openai-codex", cancel).await?;
        Ok(token.map(|access_token| CodexAccess {
            account_id: chatgpt_account_id(&access_token),
            access_token,
        }))
    }

    pub(crate) fn store(&self) -> &Arc<CredentialStore> {
        &self.store
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    pub(crate) fn sidecar(&self) -> &Sidecar {
        &self.sidecar
    }

    pub(crate) async fn reload_catalog(&self) -> Result<(), CallError> {
        let result = self.call("catalog.get", json!({})).await?;
        self.catalog.publish(Snapshot::parse(&result));
        Ok(())
    }

    /// A sign-in was saved and the catalog reloaded.
    pub(crate) async fn signed_in(&self, provider: &str) {
        self.catalog.bump();
        self.effects.provider_signed_in(provider).await;
    }

    async fn call(&self, method: &str, params: Value) -> Result<Value, CallError> {
        self.sidecar
            .call(method, params, CancellationToken::new())
            .await
    }
}

#[cfg(test)]
#[path = "tests/providers.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/transcribe.rs"]
mod transcribe_tests;
