//! How the credential of an account kind is obtained, kept fresh and applied to requests.
//! The vault is the only caller. Port of `domains/accounts/credential-provider.ts`.
//!
//! Account kinds are the extension manifest's JSON, as `nerve-extensions` defines them.

use super::blob::CredentialBlob;
use crate::ports::PortFuture;
use crate::signin::SignInInteraction;
use nerve_compat::base64;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use url::Url;

/// The credential code of an installed extension, as the extension host loaded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialCode {
    pub extension_id: String,
    /// The classic script of `dist/credentials.js`.
    pub bundle: String,
    /// SHA-256 of `bundle`: what consent covers and what a credential records.
    pub sha256: String,
    /// `signIn`, `refresh`, `apply`, `revoke`.
    pub operations: Vec<String>,
}

/// The account a provider works for: what the host knows besides the credential.
#[derive(Debug, Clone)]
pub struct ProviderAccount {
    pub id: String,
    pub kind: Arc<Value>,
    pub fields: Map<String, Value>,
    /// The credential code of the extension that defines the kind, for
    /// `provider: "extension"`.
    pub credentials: Option<Arc<CredentialCode>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ready {
    pub state: Option<Value>,
    pub identity: Option<BTreeMap<String, String>>,
    pub granted_scopes: Option<Vec<String>>,
    /// ISO time the access token expires; absent: it does not.
    pub expires_at: Option<String>,
    /// Hash of the credential code that produced this credential.
    pub code_hash: Option<String>,
}

/// The result of `sign_in` and `refresh`; the vault stores it.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Ready(Ready),
    /// Nothing usable: the user has to sign in or enter the secrets.
    NeedsSignIn(Option<String>),
    /// The service refused the client or credential for a reason the user must fix.
    Failed(Option<String>),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProviderError {
    /// The service could not be reached or failed: nothing is known about the credential.
    #[error("{0}")]
    Transient(String),
    /// `apply` found the credential unusable.
    #[error("{0}")]
    Unusable(String),
    #[error("{0}")]
    Other(String),
}

/// One hop of a request to an origin the credential may go to.
#[derive(Debug, Clone)]
pub struct ApplyRequest {
    pub method: String,
    pub url: Url,
    /// Headers of the request so far, without the credential's own.
    pub headers: BTreeMap<String, String>,
    /// The body, when it is buffered.
    pub body: Option<Arc<Vec<u8>>>,
    /// The body is a multipart form, which the reference streamed from disk.
    pub streamed: bool,
}

/// What `apply` adds to the hop; it cannot change the method, URL or body.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Applied {
    pub headers: BTreeMap<String, String>,
    pub query: BTreeMap<String, String>,
}

pub trait CredentialProvider: Send + Sync {
    /// Typed-in secrets were saved, or the user signs in. Without an `interaction` a
    /// provider that needs one answers `NeedsSignIn`.
    fn sign_in<'a>(
        &'a self,
        account: &'a ProviderAccount,
        secrets: &'a BTreeMap<String, String>,
        interaction: Option<SignInInteraction>,
    ) -> PortFuture<'a, Result<Outcome, ProviderError>>;

    /// The credential comes from an interactive sign-in, so saving secrets keeps it.
    fn interactive(&self) -> bool {
        false
    }

    /// Before expiry or after a 401. Returns the complete new state.
    fn refresh<'a>(
        &'a self,
        account: &'a ProviderAccount,
        credential: &'a CredentialBlob,
        cancel: CancellationToken,
    ) -> PortFuture<'a, Result<Outcome, ProviderError>>;

    /// Whether a refresh token or its equivalent exists.
    fn can_refresh(&self, _credential: &CredentialBlob, _account: &ProviderAccount) -> bool {
        false
    }

    /// The hash of the code that would handle the account now. A credential written by other
    /// code is not handed to it: consent covers the code it was shown.
    fn code_hash(&self, _account: &ProviderAccount) -> Option<String> {
        None
    }

    fn required_scopes(&self, _account: &ProviderAccount) -> Vec<String> {
        Vec::new()
    }

    fn apply<'a>(
        &'a self,
        account: &'a ProviderAccount,
        credential: &'a CredentialBlob,
        request: &'a ApplyRequest,
    ) -> PortFuture<'a, Result<Applied, ProviderError>>;

    /// The account is deleted; best effort.
    fn revoke<'a>(
        &'a self,
        _account: &'a ProviderAccount,
        _credential: &'a CredentialBlob,
    ) -> PortFuture<'a, ()> {
        Box::pin(async {})
    }
}

/// The typed-in secrets of a kind, in declared order: `secrets`, else its single `secret`.
pub fn secret_fields(kind: &Value) -> Vec<(String, Value)> {
    match kind["secrets"].as_object() {
        Some(secrets) => secrets
            .iter()
            .map(|(name, field)| (name.clone(), field.clone()))
            .collect(),
        None => kind
            .get("secret")
            .filter(|field| !field.is_null())
            .map(|field| vec![("secret".to_owned(), field.clone())])
            .unwrap_or_default(),
    }
}

/// Where the credential goes: the kind's `auth`, each with the secret it uses.
pub fn injections(kind: &Value) -> Vec<Value> {
    let auth = &kind["auth"];
    let list = match auth {
        Value::Null => return Vec::new(),
        Value::Array(list) => list.clone(),
        one => vec![one.clone()],
    };
    let first = secret_fields(kind)
        .into_iter()
        .next()
        .map_or_else(String::new, |field| field.0);
    list.into_iter()
        .map(|mut auth| {
            if auth["secret"].is_null() {
                auth["secret"] = json!(first);
            }
            auth
        })
        .collect()
}

/// Typed-in secrets sent as a header, a basic-auth password, a bearer token or a query
/// parameter.
pub struct StaticProvider;

impl CredentialProvider for StaticProvider {
    fn sign_in<'a>(
        &'a self,
        account: &'a ProviderAccount,
        secrets: &'a BTreeMap<String, String>,
        _: Option<SignInInteraction>,
    ) -> PortFuture<'a, Result<Outcome, ProviderError>> {
        let missing = secret_fields(&account.kind)
            .into_iter()
            .find(|(name, _)| secrets.get(name).is_none_or(String::is_empty));
        let outcome = match missing {
            Some((_, field)) => Outcome::NeedsSignIn(Some(format!(
                "Enter the {}.",
                field["label"].as_str().unwrap_or_default()
            ))),
            None => Outcome::Ready(Ready::default()),
        };
        Box::pin(async { Ok(outcome) })
    }

    fn refresh<'a>(
        &'a self,
        account: &'a ProviderAccount,
        credential: &'a CredentialBlob,
        _: CancellationToken,
    ) -> PortFuture<'a, Result<Outcome, ProviderError>> {
        // Typed-in secrets do not expire.
        let complete = secret_fields(&account.kind).iter().all(|(name, _)| {
            credential
                .secrets
                .get(name)
                .is_some_and(|secret| !secret.is_empty())
        });
        let outcome = if complete {
            Outcome::Ready(Ready::default())
        } else {
            Outcome::NeedsSignIn(None)
        };
        Box::pin(async { Ok(outcome) })
    }

    fn apply<'a>(
        &'a self,
        account: &'a ProviderAccount,
        credential: &'a CredentialBlob,
        _: &'a ApplyRequest,
    ) -> PortFuture<'a, Result<Applied, ProviderError>> {
        Box::pin(async { apply_static(account, credential) })
    }
}

fn apply_static(
    account: &ProviderAccount,
    credential: &CredentialBlob,
) -> Result<Applied, ProviderError> {
    let unusable = |message: &str| ProviderError::Unusable(message.to_owned());
    let mut applied = Applied::default();
    for auth in injections(&account.kind) {
        let secret = auth["secret"]
            .as_str()
            .and_then(|name| credential.secrets.get(name))
            .filter(|secret| !secret.is_empty())
            .ok_or_else(|| unusable("A secret is missing."))?;
        let scheme = auth["scheme"].as_str().unwrap_or_default();
        if scheme != "query" && secret.contains(['\r', '\n', '\0']) {
            return Err(unusable("A secret is not valid in a header."));
        }
        let name = auth["name"].as_str().unwrap_or_default();
        match scheme {
            "bearer" => {
                let value = format!("Bearer {secret}");
                applied.headers.insert("authorization".into(), value);
            }
            "header" => {
                let name = nerve_compat::text::to_lower_case(name);
                applied.headers.insert(name, secret.clone());
            }
            "basic" => {
                let user = auth["user"]
                    .as_str()
                    .and_then(|field| account.fields.get(field))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let pair = format!("{user}:{secret}");
                let value = format!("Basic {}", base64::encode(pair.as_bytes()));
                applied.headers.insert("authorization".into(), value);
            }
            "query" => {
                applied.query.insert(name.to_owned(), secret.clone());
            }
            _ => {}
        }
    }
    Ok(applied)
}
