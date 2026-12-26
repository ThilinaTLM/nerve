//! This area's operations and the handlers of the auth routes. The server registers and
//! mounts them after validating the parameters with the contracts. Port of the handlers in
//! `adapters/protocol/handlers/platform-method-handlers.ts`, `model.list` of
//! `conversation-channel.ts` and `adapters/http/routes/auth-routes.ts`.

use crate::accounts::health::IntegrationHealth;
use crate::accounts::service::{AccountError, AccountsService, SaveAccount};
use crate::catalog::{Catalog, custom_entry};
use crate::credentials::{CredentialKey, EnvelopeError, ProviderCredentials, SecretEnvelope};
use crate::effects::AccountEffects;
use crate::ports::{HeaderSecrets, Notices};
use crate::provider_catalog::{self, Edit, ProviderConfig};
use crate::signin::{FlowResponse, SignInError, SignInService, account_subject, sign_in_provider};
use crate::usage::UsageService;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

pub const METHODS: [&str; 17] = [
    "model.list",
    "auth.providers.list",
    "accounts.list",
    "accounts.save",
    "accounts.move",
    "accounts.duplicate",
    "accounts.clearCredentials",
    "accounts.signIn",
    "accounts.delete",
    "accounts.health.list",
    "accounts.test",
    "providerCatalog.get",
    "providerCatalog.custom.upsert",
    "providerCatalog.custom.delete",
    "providerCatalog.model.upsert",
    "providerCatalog.model.delete",
    "usage.subscription.get",
];

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct OperationError {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
}

fn error(status: u16, code: &'static str, message: impl ToString) -> OperationError {
    OperationError {
        status,
        code,
        message: message.to_string(),
    }
}

fn internal(message: impl ToString) -> OperationError {
    error(500, "INTERNAL_ERROR", message)
}

impl From<AccountError> for OperationError {
    fn from(failed: AccountError) -> OperationError {
        match failed {
            AccountError::Rejected {
                status,
                code,
                message,
            } => error(status, code, message),
            AccountError::Vault(failed) => internal(failed),
        }
    }
}

impl From<SignInError> for OperationError {
    fn from(failed: SignInError) -> OperationError {
        error(failed.status, failed.code, failed.message)
    }
}

impl From<EnvelopeError> for OperationError {
    fn from(failed: EnvelopeError) -> OperationError {
        error(400, failed.code(), failed)
    }
}

/// What the reference answers, as its validator prints it.
const ONE_KEY: &str = "[\n  {\n    \"code\": \"custom\",\n    \"path\": [],\n    \"message\": \"Provide exactly one of apiKey or encryptedApiKey.\"\n  }\n]";

fn param<T: DeserializeOwned>(params: &Value, name: &str) -> Result<T, OperationError> {
    let value = params.get(name).cloned().unwrap_or(Value::Null);
    serde_json::from_value(value)
        .map_err(|_| error(400, "BAD_REQUEST", format!("Invalid parameter: {name}.")))
}

fn serialized(value: impl Serialize) -> Result<Value, OperationError> {
    serde_json::to_value(value).map_err(internal)
}

/// What the operations work on.
pub struct Operations {
    pub accounts: Arc<AccountsService>,
    pub health: Arc<IntegrationHealth>,
    pub sign_in: SignInService,
    pub key: Arc<CredentialKey>,
    pub credentials: Arc<ProviderCredentials>,
    pub providers: Arc<dyn ProviderConfig>,
    pub header_secrets: Arc<dyn HeaderSecrets>,
    pub catalog: Arc<Catalog>,
    pub usage: Arc<UsageService>,
    pub notices: Arc<dyn Notices>,
    pub effects: Arc<dyn AccountEffects>,
}

impl Operations {
    async fn publish(&self, kind: &str, data: Value) {
        self.notices.publish(kind, data).await;
    }

    async fn account_changed(&self, kind: &str, id: &str) {
        self.effects.account_changed(kind, id).await;
        let data = json!({ "kind": kind, "accountId": id });
        self.publish("accounts.changed", data).await;
    }

    async fn account_view(&self, kind: &str, id: &str) -> Result<Value, OperationError> {
        let view = self.accounts.view(kind, id).await?;
        Ok(json!({ "account": view }))
    }

    async fn provider_list(&self) -> Result<Value, OperationError> {
        let config = self.providers.current().await;
        let names: BTreeMap<String, String> = provider_catalog::display_names(&config).collect();
        let providers = self.credentials.list(&names).await.map_err(internal)?;
        Ok(json!({ "providers": serialized(providers)? }))
    }

    async fn model_list(&self) -> Result<Value, OperationError> {
        let config = self.providers.current().await;
        let mut custom = Vec::new();
        for entry in config["models"].as_array().into_iter().flatten() {
            let secrets = Some(&*self.header_secrets);
            let entry = custom_entry(&config, entry, secrets, false).await;
            custom.push(entry.map_err(internal)?);
        }
        let models: Vec<Value> = self
            .catalog
            .snapshot()
            .list(&custom)
            .into_iter()
            .map(|model| {
                let label = format!("{} ({})", model.name, model.provider);
                let mut entry = json!({
                    "provider": model.provider,
                    "modelId": model.model_id,
                    "name": model.name,
                    "reasoning": model.reasoning,
                    "supportedThinkingLevels": model.supported_thinking_levels,
                    "input": model.input,
                    "contextWindow": model.context_window,
                    "maxOutputTokens": model.max_output_tokens,
                });
                if model.faux {
                    entry["faux"] = true.into();
                }
                entry["label"] = label.into();
                entry
            })
            .collect();
        Ok(json!({ "models": models }))
    }

    async fn save_account(&self, params: &Value) -> Result<Value, OperationError> {
        // Decrypt first, so a stale key fails before anything is written.
        let envelopes: Option<BTreeMap<String, SecretEnvelope>> = param(params, "secrets")?;
        let mut secrets = BTreeMap::new();
        for (name, envelope) in envelopes.unwrap_or_default() {
            secrets.insert(name, self.key.decrypt(&envelope)?);
        }
        let fields: Option<Map<String, Value>> = param(params, "fields")?;
        let saved = self
            .accounts
            .save(SaveAccount {
                kind: param(params, "kind")?,
                id: param(params, "id")?,
                name: param(params, "name")?,
                fields: fields.unwrap_or_default(),
                project_id: param(params, "projectId")?,
            })
            .await?;
        if !secrets.is_empty() {
            self.accounts
                .set_secrets(&saved.kind, &saved.id, secrets)
                .await?;
            self.health.forget(&saved.kind, &saved.id);
        }
        self.account_changed(&saved.kind, &saved.id).await;
        self.account_view(&saved.kind, &saved.id).await
    }

    async fn account_sign_in(&self, kind: &str, id: &str) -> Result<Value, OperationError> {
        let flow = self.accounts.sign_in_flow(kind, id).await?;
        let name = flow.account_name().to_owned();
        let (health, notices) = (self.health.clone(), self.notices.clone());
        let effects = self.effects.clone();
        let (kind_owned, id_owned) = (kind.to_owned(), id.to_owned());
        let started = self
            .sign_in
            .start(
                &account_subject(id),
                &name,
                Some((kind, id)),
                move |interaction| flow.login(interaction),
                move |_| {
                    Box::pin(async move {
                        health.forget(&kind_owned, &id_owned);
                        effects.account_changed(&kind_owned, &id_owned).await;
                        let data = json!({ "kind": kind_owned, "accountId": id_owned });
                        notices.publish("accounts.changed", data).await;
                    })
                },
            )
            .await?;
        Ok(json!({ "flow": started }))
    }

    async fn edit_catalog(&self, edit: Edit) -> Result<Value, OperationError> {
        let change = Box::new(move |stored: &Value| provider_catalog::apply(stored, edit));
        let stored = self.providers.update(change).await.map_err(internal)?;
        self.catalog.bump();
        Ok(provider_catalog::catalog_of(&stored))
    }

    async fn catalog_changed(&self, provider: &str) {
        self.effects.provider_catalog_changed(provider).await;
        let data = json!({ "provider": provider });
        self.publish("providers.catalog_changed", data.clone())
            .await;
        self.publish("auth.providers_changed", data).await;
    }

    /// An operation of `METHODS`.
    ///
    /// The server runs this, and every route handler below, on its own task: a client that
    /// goes away must not drop a change half way, between the write, its effects and its
    /// notice.
    pub async fn call(&self, method: &str, params: &Value) -> Result<Value, OperationError> {
        match method {
            "model.list" => self.model_list().await,
            "auth.providers.list" => self.provider_list().await,
            "accounts.list" => {
                let project: Option<String> = param(params, "projectId")?;
                let accounts = self.accounts.views(project.as_deref()).await?;
                let kinds = self.accounts.kinds();
                let kinds: Vec<&Value> = kinds.iter().map(|kind| &**kind).collect();
                Ok(json!({ "accounts": accounts, "kinds": kinds }))
            }
            "accounts.save" => self.save_account(params).await,
            "accounts.health.list" => Ok(json!({ "health": self.health.list().await? })),
            "providerCatalog.get" => Ok(provider_catalog::catalog_of(
                &self.providers.current().await,
            )),
            "providerCatalog.custom.upsert" => {
                let id: String = param(params, "id")?;
                let catalog = self
                    .edit_catalog(Edit::UpsertProvider(params.clone()))
                    .await?;
                self.catalog_changed(&id).await;
                Ok(catalog)
            }
            "providerCatalog.custom.delete" => {
                let id: String = param(params, "id")?;
                let catalog = self.edit_catalog(Edit::DeleteProvider(id.clone())).await?;
                self.credentials.forget(&id).await.map_err(internal)?;
                self.catalog_changed(&id).await;
                Ok(catalog)
            }
            "providerCatalog.model.upsert" => {
                let provider: String = param(params, "provider")?;
                let catalog = self.edit_catalog(Edit::UpsertModel(params.clone())).await?;
                self.catalog_changed(&provider).await;
                Ok(catalog)
            }
            "providerCatalog.model.delete" => {
                let provider: String = param(params, "provider")?;
                let model_id = param(params, "modelId")?;
                let edit = Edit::DeleteModel {
                    provider: provider.clone(),
                    model_id,
                };
                let catalog = self.edit_catalog(edit).await?;
                self.catalog_changed(&provider).await;
                Ok(catalog)
            }
            "usage.subscription.get" => {
                let usage = self.usage.snapshots(true).await;
                Ok(json!({ "usage": serialized(usage)? }))
            }
            _ => self.account_call(method, params).await,
        }
    }

    /// The operations on one account.
    async fn account_call(&self, method: &str, params: &Value) -> Result<Value, OperationError> {
        let unknown = || error(404, "NOT_FOUND", format!("Unknown method: {method}."));
        if !METHODS.contains(&method) {
            return Err(unknown());
        }
        let kind: String = param(params, "kind")?;
        let id: String = param(params, "id")?;
        let project: Option<String> = param(params, "projectId")?;
        match method {
            "accounts.move" => {
                self.accounts
                    .move_to(&kind, &id, project.as_deref())
                    .await?;
            }
            "accounts.duplicate" => {
                let name: Option<String> = param(params, "name")?;
                let copy = self
                    .accounts
                    .duplicate(&kind, &id, project.as_deref(), name.as_deref())
                    .await?;
                self.account_changed(&copy.kind, &copy.id).await;
                return self.account_view(&copy.kind, &copy.id).await;
            }
            "accounts.clearCredentials" => {
                self.accounts.clear_credentials(&kind, &id).await?;
                self.health.forget(&kind, &id);
            }
            "accounts.signIn" => return self.account_sign_in(&kind, &id).await,
            "accounts.delete" => {
                let deleted = self.accounts.delete(&kind, &id).await?;
                if deleted {
                    self.health.forget(&kind, &id);
                    self.account_changed(&kind, &id).await;
                }
                return Ok(json!({ "deleted": deleted }));
            }
            "accounts.test" => {
                return Ok(json!({ "health": self.health.check(&kind, &id).await? }));
            }
            _ => return Err(unknown()),
        }
        self.account_changed(&kind, &id).await;
        self.account_view(&kind, &id).await
    }

    // The auth routes.

    /// `GET /auth/providers`.
    pub async fn auth_providers(&self) -> Result<Value, OperationError> {
        self.provider_list().await
    }

    /// `GET /auth/credential-key`.
    pub fn credential_key(&self) -> Result<Value, OperationError> {
        serialized(self.key.public())
    }

    /// `POST /auth/oauth/flows`.
    pub async fn start_flow(&self, provider: &str) -> Result<Value, OperationError> {
        let flow = sign_in_provider(
            &self.sign_in,
            self.credentials.clone(),
            self.notices.clone(),
            provider,
        );
        Ok(json!({ "flow": flow.await? }))
    }

    /// `GET /auth/oauth/flows/:flowId`.
    pub async fn flow(&self, flow_id: &str) -> Result<Value, OperationError> {
        Ok(json!({ "flow": self.sign_in.get(flow_id).await? }))
    }

    /// `POST /auth/oauth/flows/:flowId/respond`.
    pub async fn respond_flow(
        &self,
        flow_id: &str,
        response: FlowResponse,
    ) -> Result<Value, OperationError> {
        Ok(json!({ "flow": self.sign_in.respond(flow_id, response).await? }))
    }

    /// `POST /auth/oauth/flows/:flowId/cancel`.
    pub async fn cancel_flow(&self, flow_id: &str) -> Result<Value, OperationError> {
        Ok(json!({ "flow": self.sign_in.cancel(flow_id).await? }))
    }

    async fn delete_credential(
        &self,
        provider: &str,
        event: &str,
    ) -> Result<Value, OperationError> {
        self.credentials.delete(provider).await.map_err(internal)?;
        let data = json!({ "provider": provider });
        self.publish(event, data.clone()).await;
        self.publish("auth.providers_changed", data).await;
        Ok(json!({ "ok": true }))
    }

    /// `DELETE /auth/providers/:provider`.
    pub async fn delete_auth_provider(&self, provider: &str) -> Result<Value, OperationError> {
        self.delete_credential(provider, "auth.credential_deleted")
            .await
    }

    /// `DELETE /provider-keys/:provider`.
    pub async fn delete_provider_key(&self, provider: &str) -> Result<Value, OperationError> {
        self.delete_credential(provider, "secrets.provider_key_deleted")
            .await
    }

    /// `GET /provider-keys`.
    pub async fn provider_keys(&self) -> Result<Value, OperationError> {
        let list = self.provider_list().await?;
        let keys: Vec<Value> = list["providers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|provider| provider["supportsApiKey"] == true)
            .map(|provider| {
                json!({
                    "provider": provider["provider"],
                    "envVar": provider["envVar"].as_str().unwrap_or_default(),
                    "configured": provider["credentialType"] == "api_key",
                })
            })
            .collect();
        Ok(json!({ "keys": keys }))
    }

    /// `PUT /provider-keys`; the key comes sealed or plain.
    pub async fn set_provider_key(&self, body: &Value) -> Result<Value, OperationError> {
        let provider: String = param(body, "provider")?;
        let sealed: Option<SecretEnvelope> = param(body, "encryptedApiKey")?;
        // The request schema's refinement: exactly one of the two.
        let plain = body["apiKey"].as_str().is_some_and(|key| !key.is_empty());
        if plain == sealed.is_some() {
            return Err(internal(ONE_KEY));
        }
        let key: Option<String> = match sealed {
            Some(sealed) => Some(self.key.decrypt(&sealed)?),
            None => param(body, "apiKey")?,
        };
        let key = key
            .filter(|key| !key.is_empty())
            .ok_or_else(|| internal("Missing API key."))?;
        self.credentials
            .set_api_key(&provider, &key)
            .await
            .map_err(internal)?;
        let data = json!({ "provider": provider });
        self.publish("secrets.provider_key_set", data.clone()).await;
        self.publish("auth.providers_changed", data).await;
        Ok(json!({ "ok": true }))
    }
}

#[cfg(test)]
#[path = "tests/operations.rs"]
mod tests;
