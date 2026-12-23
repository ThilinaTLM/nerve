//! Connections › Providers (the web's `views/pages/providers`): subscriptions
//! and API keys, and the custom providers and custom models sub-pages. User
//! level only.

mod add_dialog;
mod auth;
mod custom_dialog;
mod model_dialog;
mod model_json;
pub mod page;

use std::rc::Rc;

use nerve_client::contracts::CredentialKey;
use serde_json::{Value, json};

use super::api::{Method, SettingsApi};

/// Stores a provider's API key; it leaves only as an envelope encrypted for
/// this daemon.
async fn store_key(api: Rc<dyn SettingsApi>, provider: String, key: String) -> Result<(), String> {
    let public: CredentialKey =
        serde_json::from_value(api.call(Method::CredentialKey, json!({})).await?)
            .map_err(|e| e.to_string())?;
    let envelope = nerve_client::encrypt_secret(&public, &key)
        .map_err(|_| "Could not encrypt the secret.".to_string())?;
    let envelope: Value = serde_json::to_value(envelope).map_err(|e| e.to_string())?;
    let params = json!({ "provider": provider, "encryptedApiKey": envelope });
    api.call(Method::ProviderKeySet, params).await?;
    Ok(())
}
