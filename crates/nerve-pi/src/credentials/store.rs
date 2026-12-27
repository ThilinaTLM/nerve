//! Port of `domains/auth/pi-ai-credential-store.ts`. Release 0.44 reads the same names.
//! Every write of one provider's credential takes that provider's lock; a refresh in the
//! sidecar holds it from `cred.lock` to `cred.commit`.

use crate::ports::{HeaderSecrets, PortFuture, ProviderKeys, SecretError};
use nerve_compat::{json as compat_json, order};
use nerve_storage::secrets::SecretStore;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::OwnedMutexGuard;
use tokio::time::Instant;

fn api_key_name(provider: &str) -> String {
    format!("provider:{provider}:apiKey")
}

fn oauth_name(provider: &str) -> String {
    format!("provider:{provider}:oauth")
}

fn failed(error: impl std::fmt::Display) -> SecretError {
    SecretError(error.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialType {
    ApiKey,
    Oauth,
}

impl CredentialType {
    pub fn name(self) -> &'static str {
        match self {
            CredentialType::ApiKey => "api_key",
            CredentialType::Oauth => "oauth",
        }
    }
}

struct Held {
    provider: String,
    current: Option<Value>,
    since: Instant,
    _guard: OwnedMutexGuard<()>,
}

/// A granted lease: its id and the credential that was stored when it was taken.
#[derive(Debug)]
pub struct Lease {
    pub id: String,
    pub credential: Option<Value>,
}

pub(crate) struct SigningIn {
    store: Arc<CredentialStore>,
    provider: String,
}

impl Drop for SigningIn {
    fn drop(&mut self) {
        self.store.signing_in.lock().unwrap().remove(&self.provider);
    }
}

pub struct CredentialStore {
    secrets: SecretStore,
    locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    leases: Mutex<HashMap<String, Held>>,
    next_lease: AtomicU64,
    /// Providers whose sign-in is running: what it writes is not a refresh.
    signing_in: Mutex<HashSet<String>>,
}

impl CredentialStore {
    pub fn new(secrets: SecretStore) -> CredentialStore {
        CredentialStore {
            secrets,
            locks: Mutex::default(),
            leases: Mutex::default(),
            next_lease: AtomicU64::new(1),
            signing_in: Mutex::default(),
        }
    }

    async fn lock(&self, provider: &str) -> OwnedMutexGuard<()> {
        let lock = self
            .locks
            .lock()
            .unwrap()
            .entry(provider.to_owned())
            .or_default()
            .clone();
        lock.lock_owned().await
    }

    async fn secret(&self, name: &str) -> Result<Option<String>, SecretError> {
        self.secrets.get(name).await.map_err(failed)
    }

    /// pi's credential object. An OAuth sign-in wins; one of the wrong shape falls back to
    /// the API key.
    pub async fn read(&self, provider: &str) -> Result<Option<Value>, SecretError> {
        if let Some(text) = self.secret(&oauth_name(provider)).await?
            && !text.is_empty()
        {
            let value = compat_json::parse(&text).map_err(failed)?;
            if value["type"] == "oauth"
                && value["access"].is_string()
                && value["refresh"].is_string()
                && value["expires"].is_number()
            {
                return Ok(Some(value));
            }
        }
        let key = self.secret(&api_key_name(provider)).await?;
        Ok(key
            .filter(|key| !key.is_empty())
            .map(|key| json!({ "type": "api_key", "key": key })))
    }

    /// The providers with a stored credential, in locale order.
    pub async fn list(&self) -> Result<Vec<(String, CredentialType)>, SecretError> {
        let mut found: BTreeMap<String, CredentialType> = BTreeMap::new();
        for name in self.secrets.list().await.map_err(failed)? {
            let Some(rest) = name.strip_prefix("provider:") else {
                continue;
            };
            let entry = rest
                .strip_suffix(":apiKey")
                .map(|provider| (provider, CredentialType::ApiKey))
                .or_else(|| {
                    rest.strip_suffix(":oauth")
                        .map(|provider| (provider, CredentialType::Oauth))
                });
            if let Some((provider, kind)) = entry
                && !provider.is_empty()
            {
                found.insert(provider.to_owned(), kind);
            }
        }
        let mut list: Vec<_> = found.into_iter().collect();
        list.sort_by(|a, b| order::locale_compare(&a.0, &b.0));
        Ok(list)
    }

    /// Waits for the provider's lock and reads under it.
    pub async fn lease(&self, provider: &str) -> Result<Lease, SecretError> {
        let guard = self.lock(provider).await;
        let current = self.read(provider).await?;
        let id = format!("lease-{}", self.next_lease.fetch_add(1, Ordering::Relaxed));
        let held = Held {
            provider: provider.to_owned(),
            current: current.clone(),
            since: Instant::now(),
            _guard: guard,
        };
        self.leases.lock().unwrap().insert(id.clone(), held);
        Ok(Lease {
            id,
            credential: current,
        })
    }

    /// Writes `next`, if any, releases the lease and returns what is stored now.
    pub async fn commit(
        &self,
        lease: &str,
        next: Option<Value>,
    ) -> Result<Option<Value>, SecretError> {
        let held = self.leases.lock().unwrap().remove(lease);
        let held = held.ok_or_else(|| SecretError("Unknown credential lease".into()))?;
        match next {
            Some(next) => {
                self.write(&held.provider, &next).await?;
                Ok(Some(next))
            }
            None => Ok(held.current),
        }
    }

    pub fn release_all(&self) {
        self.leases.lock().unwrap().clear();
    }

    pub fn oldest_lease(&self) -> Option<Duration> {
        let leases = self.leases.lock().unwrap();
        leases.values().map(|held| held.since.elapsed()).max()
    }

    /// Held while the sidecar signs `provider` in.
    pub(crate) fn signing_in(self: &Arc<Self>, provider: &str) -> SigningIn {
        self.signing_in.lock().unwrap().insert(provider.to_owned());
        SigningIn {
            store: self.clone(),
            provider: provider.to_owned(),
        }
    }

    /// The provider of a lease, if committing `next` to it refreshes its sign-in.
    pub(crate) fn refreshes(&self, lease: &str, next: &Value) -> Option<String> {
        let leases = self.leases.lock().unwrap();
        let held = leases.get(lease)?;
        let current = held.current.as_ref()?;
        let refreshed = current["type"] == "oauth"
            && next["type"] == "oauth"
            && current["access"] != next["access"]
            && !self.signing_in.lock().unwrap().contains(&held.provider);
        refreshed.then(|| held.provider.clone())
    }

    pub async fn set_api_key(&self, provider: &str, key: &str) -> Result<(), SecretError> {
        let _guard = self.lock(provider).await;
        self.write(provider, &json!({ "type": "api_key", "key": key }))
            .await
    }

    pub async fn delete(&self, provider: &str) -> Result<(), SecretError> {
        let _guard = self.lock(provider).await;
        for name in [api_key_name(provider), oauth_name(provider)] {
            self.secrets.delete(&name).await.map_err(failed)?;
        }
        Ok(())
    }

    /// The caller holds the provider's lock. Writing one kind deletes the other.
    async fn write(&self, provider: &str, credential: &Value) -> Result<(), SecretError> {
        let (name, value, other) = if credential["type"] == "oauth" {
            let value = compat_json::stringify(credential).map_err(failed)?;
            (oauth_name(provider), value, api_key_name(provider))
        } else {
            let key = credential["key"].as_str().filter(|key| !key.is_empty());
            let key = key.ok_or_else(|| {
                SecretError(format!("API-key credential for {provider} has no key"))
            })?;
            (api_key_name(provider), key.to_owned(), oauth_name(provider))
        };
        self.secrets.set(&name, &value).await.map_err(failed)?;
        self.secrets.delete(&other).await.map_err(failed)
    }
}

impl HeaderSecrets for CredentialStore {
    fn get<'a>(&'a self, name: &'a str) -> PortFuture<'a, Result<Option<String>, SecretError>> {
        Box::pin(self.secret(name))
    }
}

impl ProviderKeys for CredentialStore {
    fn stored<'a>(
        &'a self,
        provider: &'a str,
    ) -> PortFuture<'a, Result<Option<String>, SecretError>> {
        Box::pin(async move {
            let Some(credential) = self.read(provider).await? else {
                return Ok(None);
            };
            let member = if credential["type"] == "oauth" {
                "access"
            } else {
                "key"
            };
            Ok(credential[member].as_str().map(str::to_owned))
        })
    }
}

#[cfg(test)]
#[path = "tests/store.rs"]
mod tests;
