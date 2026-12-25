//! Subscription usage of the OAuth providers (Anthropic and Codex time windows,
//! Copilot monthly allowances). Refreshing is request driven: clients poll, and each
//! provider is asked at most every 30 seconds.

mod fetch;
mod parse;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use nerve_contracts::{SubscriptionUsageProvider, UsageSubscriptionUpdatedNotice};

pub use parse::{copilot_api_host, parse_anthropic, parse_codex, parse_copilot};

use self::fetch::Fetcher;
use crate::ports::Notices;

const MIN_REFRESH_INTERVAL: Duration = Duration::from_secs(30);
const UPDATED_NOTICE: &str = "usage.subscription.updated";

/// A normalized snapshot of one provider.
pub type SubscriptionUsage = UsageSubscriptionUpdatedNotice;

/// A stored OAuth sign-in.
#[derive(Clone)]
pub struct OauthCredential {
    pub refresh: Option<String>,
    pub enterprise_url: Option<String>,
}

/// The sign-ins this service reads.
#[async_trait]
pub trait UsageAuth: Send + Sync {
    /// `None` unless the provider is signed in with OAuth.
    async fn oauth(&self, provider: &str) -> Option<OauthCredential>;
    /// The access token, refreshed when it expired.
    async fn api_key(&self, provider: &str) -> Option<String>;
}

/// Where the providers answer; tests point them at a local server.
#[derive(Clone)]
pub struct UsageEndpoints {
    pub anthropic: String,
    pub codex: String,
    /// `None` uses the host of the signed-in GitHub account.
    pub copilot: Option<String>,
}

impl Default for UsageEndpoints {
    fn default() -> Self {
        Self {
            anthropic: "https://api.anthropic.com/api/oauth/usage".to_owned(),
            codex: "https://chatgpt.com/backend-api/wham/usage".to_owned(),
            copilot: None,
        }
    }
}

const PROVIDERS: [SubscriptionUsageProvider; 3] = [
    SubscriptionUsageProvider::Anthropic,
    SubscriptionUsageProvider::OpenaiCodex,
    SubscriptionUsageProvider::GithubCopilot,
];

struct Provider {
    id: SubscriptionUsageProvider,
    /// One refresh at a time; holds when the provider was last asked.
    refresh: tokio::sync::Mutex<Refresh>,
}

struct Refresh {
    attempted: Option<Instant>,
    fetcher: Fetcher,
}

struct Inner {
    auth: Arc<dyn UsageAuth>,
    notices: Arc<dyn Notices>,
    endpoints: UsageEndpoints,
    providers: Vec<Provider>,
    snapshots: Mutex<HashMap<&'static str, SubscriptionUsage>>,
    stopped: AtomicBool,
}

#[derive(Clone)]
pub struct SubscriptionUsageService(Arc<Inner>);

impl SubscriptionUsageService {
    /// `cache_dir` holds the persisted snapshots (`<home>/cache/usage`).
    pub fn new(
        auth: Arc<dyn UsageAuth>,
        notices: Arc<dyn Notices>,
        cache_dir: PathBuf,
        endpoints: UsageEndpoints,
    ) -> Self {
        let providers = PROVIDERS
            .into_iter()
            .map(|id| Provider {
                id,
                refresh: tokio::sync::Mutex::new(Refresh {
                    attempted: None,
                    fetcher: Fetcher::new(id, cache_dir.clone()),
                }),
            })
            .collect();
        Self(Arc::new(Inner {
            auth,
            notices,
            endpoints,
            providers,
            snapshots: Mutex::default(),
            stopped: AtomicBool::new(false),
        }))
    }

    /// Current snapshots, after asking the providers again when `refresh` is set.
    pub async fn snapshots(&self, refresh: bool) -> Vec<SubscriptionUsage> {
        if refresh {
            // In its own task, so that no fetch outlives `stop` with its caller gone.
            futures::future::join_all(self.0.providers.iter().map(|provider| {
                let this = self.clone();
                let id = provider.id;
                tokio::spawn(async move { this.refresh(id).await })
            }))
            .await;
        }
        let mut configured = Vec::new();
        for provider in &self.0.providers {
            let id = provider.id.as_str();
            let signed_in = self.0.auth.oauth(id).await.is_some();
            let mut snapshots = self.lock();
            if !signed_in {
                snapshots.remove(id);
            } else if let Some(snapshot) = snapshots.get(id) {
                configured.push(snapshot.clone());
            }
        }
        configured
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<&'static str, SubscriptionUsage>> {
        self.0
            .snapshots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    async fn refresh(&self, id: SubscriptionUsageProvider) {
        let Some(provider) = self.0.providers.iter().find(|p| p.id == id) else {
            return;
        };
        let mut refresh = provider.refresh.lock().await;
        if self.0.stopped.load(Ordering::SeqCst) {
            return;
        }
        let name = id.as_str();
        let Some(credential) = self.0.auth.oauth(name).await else {
            self.lock().remove(name);
            return;
        };
        if refresh
            .attempted
            .is_some_and(|at| at.elapsed() < MIN_REFRESH_INTERVAL)
        {
            return;
        }
        let Some(request) = self.request(id, credential).await else {
            return;
        };
        refresh.attempted = Some(Instant::now());
        let Some(data) = refresh.fetcher.fetch(request).await else {
            return;
        };
        let changed = {
            let mut snapshots = self.lock();
            let changed = snapshots.get(name).is_none_or(|previous| {
                previous.plan_type != data.plan_type || previous.quotas != data.quotas
            });
            snapshots.insert(name, data.clone());
            changed
        };
        if changed && let Ok(value) = serde_json::to_value(&data) {
            self.0.notices.publish(UPDATED_NOTICE, value);
        }
    }

    async fn request(
        &self,
        id: SubscriptionUsageProvider,
        credential: OauthCredential,
    ) -> Option<fetch::Request> {
        let endpoints = &self.0.endpoints;
        // Copilot's quota endpoint takes the stored GitHub token, not the exchanged one.
        if id == SubscriptionUsageProvider::GithubCopilot {
            let token = credential.refresh.filter(|token| !token.is_empty())?;
            let url = endpoints.copilot.clone().unwrap_or_else(|| {
                let host = copilot_api_host(credential.enterprise_url.as_deref());
                format!("https://{host}/copilot_internal/user")
            });
            return Some(fetch::Request::copilot(url, &token));
        }
        let token = self.0.auth.api_key(id.as_str()).await?;
        if token.is_empty() {
            return None;
        }
        Some(if id == SubscriptionUsageProvider::Anthropic {
            fetch::Request::anthropic(endpoints.anthropic.clone(), &token)
        } else {
            fetch::Request::codex(endpoints.codex.clone(), &token)
        })
    }

    /// Rejects new refreshes and waits for the running ones.
    pub async fn stop(&self) {
        self.0.stopped.store(true, Ordering::SeqCst);
        for provider in &self.0.providers {
            drop(provider.refresh.lock().await);
        }
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
