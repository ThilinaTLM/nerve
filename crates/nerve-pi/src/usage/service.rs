//! Port of `domains/usage/subscription-usage-service.ts`.

use super::fetch::{Cache, Request};
use super::parse::{
    Usage, UsageProvider, codex_account_id, copilot_api_host, parse_anthropic, parse_codex,
    parse_copilot,
};
use crate::credentials::ProviderCredentials;
use crate::ports::{Notices, PortFuture};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

const MIN_REFRESH_INTERVAL: Duration = Duration::from_secs(30);
const EVENT: &str = "usage.subscription.updated";

/// The GitHub token of a Copilot sign-in; not the exchanged Copilot token, which the quota
/// endpoint rejects.
#[derive(Debug, Clone)]
pub struct CopilotToken {
    pub github_token: String,
    pub enterprise_url: Option<String>,
}

/// The stored sign-ins. Errors count as a transient failure.
pub trait UsageCredentials: Send + Sync {
    /// Whether an OAuth sign-in is stored.
    fn signed_in<'a>(&'a self, provider: &'a str) -> PortFuture<'a, Option<bool>>;
    /// The request token; refreshed when it is about to expire.
    fn token<'a>(&'a self, provider: &'a str) -> PortFuture<'a, Option<String>>;
    fn copilot<'a>(&'a self) -> PortFuture<'a, Option<CopilotToken>>;
}

impl UsageCredentials for ProviderCredentials {
    fn signed_in<'a>(&'a self, provider: &'a str) -> PortFuture<'a, Option<bool>> {
        Box::pin(async move {
            let credential = self.store().read(provider).await.ok()?;
            Some(credential.is_some_and(|credential| credential["type"] == "oauth"))
        })
    }

    fn token<'a>(&'a self, provider: &'a str) -> PortFuture<'a, Option<String>> {
        Box::pin(async move {
            let cancel = CancellationToken::new();
            self.api_key(provider, cancel).await.ok()?
        })
    }

    fn copilot<'a>(&'a self) -> PortFuture<'a, Option<CopilotToken>> {
        Box::pin(async move {
            let credential = self.store().read("github-copilot").await.ok()??;
            if credential["type"] != "oauth" {
                return None;
            }
            let token = credential["refresh"].as_str()?;
            (!token.is_empty()).then(|| CopilotToken {
                github_token: token.to_owned(),
                enterprise_url: credential["enterpriseUrl"].as_str().map(str::to_owned),
            })
        })
    }
}

/// The endpoints; tests point them at a fake service.
#[derive(Debug, Clone)]
pub struct Endpoints {
    pub anthropic: String,
    pub codex: String,
    /// Replaces `https://<api host>` of Copilot.
    pub copilot: Option<String>,
}

impl Default for Endpoints {
    fn default() -> Self {
        Endpoints {
            anthropic: "https://api.anthropic.com/api/oauth/usage".into(),
            codex: "https://chatgpt.com/backend-api/wham/usage".into(),
            copilot: None,
        }
    }
}

struct Provider {
    cache: Cache,
    last_attempt: Option<Instant>,
}

struct Inner {
    credentials: Arc<dyn UsageCredentials>,
    notices: Arc<dyn Notices>,
    endpoints: Endpoints,
    /// One lock per provider: a refresh in flight is shared.
    providers: HashMap<UsageProvider, tokio::sync::Mutex<Provider>>,
    snapshots: Mutex<HashMap<UsageProvider, Usage>>,
    stopped: AtomicBool,
}

#[derive(Clone)]
pub struct UsageService {
    inner: Arc<Inner>,
}

impl UsageService {
    /// `directory` is `cache/usage` of the home.
    pub fn new(
        directory: &Path,
        credentials: Arc<dyn UsageCredentials>,
        notices: Arc<dyn Notices>,
        endpoints: Endpoints,
    ) -> UsageService {
        let providers = UsageProvider::ALL
            .into_iter()
            .map(|provider| {
                let state = Provider {
                    cache: Cache::new(directory, provider),
                    last_attempt: None,
                };
                (provider, tokio::sync::Mutex::new(state))
            })
            .collect();
        UsageService {
            inner: Arc::new(Inner {
                credentials,
                notices,
                endpoints,
                providers,
                snapshots: Mutex::default(),
                stopped: AtomicBool::new(false),
            }),
        }
    }

    /// The snapshots of the signed-in providers, refreshed first when asked.
    pub async fn snapshots(&self, refresh: bool) -> Vec<Usage> {
        if refresh {
            // A task per provider: a refresh finishes when the client disconnects.
            let tasks = UsageProvider::ALL.map(|provider| {
                let inner = self.inner.clone();
                tokio::spawn(async move { inner.refresh(provider).await })
            });
            for task in tasks {
                let _ = task.await;
            }
        }
        let mut found = Vec::new();
        for provider in UsageProvider::ALL {
            let signed_in = self.inner.credentials.signed_in(provider.id()).await;
            let mut snapshots = self.inner.snapshots.lock().unwrap();
            if signed_in != Some(true) {
                snapshots.remove(&provider);
            } else if let Some(snapshot) = snapshots.get(&provider) {
                found.push(snapshot.clone());
            }
        }
        found
    }

    /// Refuses new refreshes and waits for those in flight, so no request or cache write
    /// outlives shutdown.
    pub async fn stop(&self) {
        self.inner.stopped.store(true, Ordering::SeqCst);
        for provider in self.inner.providers.values() {
            drop(provider.lock().await);
        }
    }
}

impl Inner {
    async fn refresh(&self, provider: UsageProvider) {
        let Some(state) = self.providers.get(&provider) else {
            return;
        };
        let mut state = state.lock().await;
        if self.stopped.load(Ordering::SeqCst) {
            return;
        }
        match self.credentials.signed_in(provider.id()).await {
            Some(true) => {}
            Some(false) => {
                self.snapshots.lock().unwrap().remove(&provider);
                return;
            }
            None => return,
        }
        let recent = state
            .last_attempt
            .is_some_and(|at| at.elapsed() < MIN_REFRESH_INTERVAL);
        if recent {
            return;
        }
        let Some(request) = self.request(provider).await else {
            return;
        };
        state.last_attempt = Some(Instant::now());
        let parse = |body: &str| match provider {
            UsageProvider::Anthropic => parse_anthropic(body),
            UsageProvider::OpenaiCodex => parse_codex(&serde_json::from_str(body).ok()?),
            UsageProvider::GithubCopilot => parse_copilot(&serde_json::from_str(body).ok()?),
        };
        let Some(data) = state.cache.fetch(request, parse).await else {
            return;
        };
        let changed = {
            let mut snapshots = self.snapshots.lock().unwrap();
            let changed = snapshots.get(&provider).is_none_or(|previous| {
                previous.plan_type != data.plan_type || previous.quotas != data.quotas
            });
            snapshots.insert(provider, data.clone());
            changed
        };
        if changed && let Ok(data) = serde_json::to_value(&data) {
            self.notices.publish(EVENT, data).await;
        }
    }

    async fn request(&self, provider: UsageProvider) -> Option<Request> {
        let accept = ("accept", "application/json".to_owned());
        if provider == UsageProvider::GithubCopilot {
            let copilot = self.credentials.copilot().await?;
            let host = copilot_api_host(copilot.enterprise_url.as_deref());
            let base = self.endpoints.copilot.clone();
            let base = base.unwrap_or_else(|| format!("https://{host}"));
            // The client identity pi-ai uses for the Copilot token exchange.
            return Some(Request {
                url: format!("{base}/copilot_internal/user"),
                headers: vec![
                    ("User-Agent", "GitHubCopilotChat/0.35.0".into()),
                    ("Editor-Version", "vscode/1.107.0".into()),
                    ("Editor-Plugin-Version", "copilot-chat/0.35.0".into()),
                    ("Copilot-Integration-Id", "vscode-chat".into()),
                    ("Authorization", format!("token {}", copilot.github_token)),
                    accept,
                ],
                follow_redirects: false,
            });
        }
        let token = self.credentials.token(provider.id()).await?;
        if token.is_empty() {
            return None;
        }
        let authorization = ("Authorization", format!("Bearer {token}"));
        let request = if provider == UsageProvider::Anthropic {
            Request {
                url: self.endpoints.anthropic.clone(),
                headers: vec![authorization, ("anthropic-beta", "oauth-2025-04-20".into())],
                follow_redirects: true,
            }
        } else {
            let mut headers = vec![authorization, accept, ("user-agent", "nerve/0.0.0".into())];
            if let Some(account) = codex_account_id(&token) {
                headers.push(("chatgpt-account-id", account));
            }
            Request {
                url: self.endpoints.codex.clone(),
                headers,
                follow_redirects: true,
            }
        };
        Some(request)
    }
}

#[cfg(test)]
#[path = "tests/service.rs"]
mod tests;
