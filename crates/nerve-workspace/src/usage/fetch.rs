//! One provider's usage fetch with an in-process cache, a file cache and a lock file
//! for rate-limit backoff across processes. The last good snapshot is served on
//! transient failures.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nerve_contracts::SubscriptionUsageProvider;
use serde_json::{Value, json};

use super::{SubscriptionUsage, parse};

const API_TIMEOUT: Duration = Duration::from_secs(5);
const DEFAULT_BACKOFF_MS: i64 = 30_000;
const CACHE_MAX_AGE_MS: i64 = 30_000;
const LOCK_MAX_AGE_MS: i64 = 10_000;

pub(super) struct Request {
    url: String,
    headers: Vec<(&'static str, String)>,
    follow_redirects: bool,
}

impl Request {
    pub(super) fn anthropic(url: String, token: &str) -> Self {
        Self {
            url,
            headers: vec![
                ("authorization", format!("Bearer {token}")),
                ("anthropic-beta", "oauth-2025-04-20".to_owned()),
            ],
            follow_redirects: true,
        }
    }

    pub(super) fn codex(url: String, token: &str) -> Self {
        let mut headers = vec![
            ("authorization", format!("Bearer {token}")),
            ("accept", "application/json".to_owned()),
            ("user-agent", "nerve/0.0.0".to_owned()),
        ];
        if let Some(account) = parse::codex_account_id(token) {
            headers.push(("chatgpt-account-id", account));
        }
        Self {
            url,
            headers,
            follow_redirects: true,
        }
    }

    /// The same client identity pi-ai uses for the Copilot token exchange.
    pub(super) fn copilot(url: String, token: &str) -> Self {
        Self {
            url,
            headers: vec![
                ("user-agent", "GitHubCopilotChat/0.35.0".to_owned()),
                ("editor-version", "vscode/1.107.0".to_owned()),
                ("editor-plugin-version", "copilot-chat/0.35.0".to_owned()),
                ("copilot-integration-id", "vscode-chat".to_owned()),
                ("authorization", format!("token {token}")),
                ("accept", "application/json".to_owned()),
            ],
            follow_redirects: false,
        }
    }
}

enum Response {
    Success(String),
    RateLimited(i64),
    Error,
}

struct Cache {
    data: Option<SubscriptionUsage>,
    time: i64,
    blocked_until: i64,
}

pub(super) struct Fetcher {
    provider: SubscriptionUsageProvider,
    directory: PathBuf,
    cache: Option<Cache>,
}

fn epoch_ms(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis() as i64)
}

async fn modified_ms(path: &Path) -> Option<i64> {
    Some(epoch_ms(
        tokio::fs::metadata(path).await.ok()?.modified().ok()?,
    ))
}

async fn read_lock(path: &Path, now: i64) -> Option<i64> {
    let text = tokio::fs::read_to_string(path).await.ok();
    let parsed = text.and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let blocked_until = match parsed {
        Some(value) => value["blockedUntil"].as_i64(),
        // A half-written lock counts from when it was written.
        None => modified_ms(path).await.map(|at| at + LOCK_MAX_AGE_MS),
    };
    blocked_until.filter(|until| *until > now)
}

/// `Retry-After` as seconds or an HTTP date.
fn retry_after_ms(header: Option<&str>, now: i64) -> Option<i64> {
    let trimmed = header?.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        let seconds: i64 = trimmed.parse().ok()?;
        return (seconds > 0).then(|| seconds.saturating_mul(1000));
    }
    let at = nerve_compat::date::parse(trimmed)?.epoch_ms(0);
    (at > now).then(|| at - now)
}

async fn get(request: Request, now: i64) -> Response {
    let builder = if request.follow_redirects {
        nerve_net::builder()
    } else {
        nerve_net::builder().map(|builder| builder.redirect(reqwest::redirect::Policy::none()))
    };
    let Ok(Ok(client)) = builder.map(reqwest::ClientBuilder::build) else {
        return Response::Error;
    };
    let mut call = client.get(&request.url).timeout(API_TIMEOUT);
    for (name, value) in request.headers {
        call = call.header(name, value);
    }
    let Ok(response) = call.send().await else {
        return Response::Error;
    };
    let status = response.status();
    if status.is_success() {
        return response
            .text()
            .await
            .map_or(Response::Error, Response::Success);
    }
    if status.as_u16() == 429 {
        let header = response
            .headers()
            .get("retry-after")
            .and_then(|value| value.to_str().ok());
        return Response::RateLimited(retry_after_ms(header, now).unwrap_or(DEFAULT_BACKOFF_MS));
    }
    Response::Error
}

impl Fetcher {
    pub(super) fn new(provider: SubscriptionUsageProvider, directory: PathBuf) -> Self {
        Self {
            provider,
            directory,
            cache: None,
        }
    }

    fn file(&self, suffix: &str) -> PathBuf {
        let name = match self.provider {
            SubscriptionUsageProvider::Anthropic => "anthropic",
            SubscriptionUsageProvider::OpenaiCodex => "codex",
            SubscriptionUsageProvider::GithubCopilot => "copilot",
        };
        self.directory.join(format!("{name}-usage.{suffix}"))
    }

    /// Best effort: the caches only save requests.
    async fn write(&self, path: &Path, text: String) {
        if tokio::fs::create_dir_all(&self.directory).await.is_ok() {
            let _ = tokio::fs::write(path, text).await;
        }
    }

    async fn write_lock(&self, blocked_until: i64) {
        let text = json!({ "blockedUntil": blocked_until }).to_string();
        self.write(&self.file("lock"), text).await;
    }

    async fn read_file(&self) -> Option<(SubscriptionUsage, i64)> {
        let path = self.file("json");
        let text = tokio::fs::read_to_string(&path).await.ok()?;
        let data: SubscriptionUsage = serde_json::from_str(&text).ok()?;
        if data.provider != self.provider {
            return None;
        }
        Some((data, modified_ms(&path).await?))
    }

    pub(super) async fn fetch(&mut self, request: Request) -> Option<SubscriptionUsage> {
        let now = epoch_ms(SystemTime::now());
        if let Some(cache) = &self.cache
            && now - cache.time < CACHE_MAX_AGE_MS
            && cache.blocked_until <= now
        {
            return cache.data.clone();
        }
        let file = self.read_file().await;
        if let Some((data, time)) = &file
            && now - time < CACHE_MAX_AGE_MS
        {
            self.cache = Some(Cache {
                data: Some(data.clone()),
                time: *time,
                blocked_until: 0,
            });
            return Some(data.clone());
        }
        let last = self
            .cache
            .as_ref()
            .and_then(|cache| cache.data.clone())
            .or(file.map(|(data, _)| data));
        if self
            .cache
            .as_ref()
            .is_some_and(|cache| cache.blocked_until > now)
        {
            return last;
        }
        if let Some(until) = read_lock(&self.file("lock"), now).await {
            self.cache = Some(Cache {
                data: last.clone(),
                time: now,
                blocked_until: until,
            });
            return last;
        }
        self.write_lock(now + LOCK_MAX_AGE_MS).await;
        let backoff = match get(request, now).await {
            Response::Success(body) => match parse::response(self.provider, &body, now) {
                Some(data) => {
                    self.cache = Some(Cache {
                        data: Some(data.clone()),
                        time: now,
                        blocked_until: 0,
                    });
                    if let Ok(text) = serde_json::to_string(&data) {
                        self.write(&self.file("json"), text).await;
                    }
                    return Some(data);
                }
                None => DEFAULT_BACKOFF_MS,
            },
            Response::RateLimited(after) => after,
            Response::Error => DEFAULT_BACKOFF_MS,
        };
        self.write_lock(now.saturating_add(backoff)).await;
        self.cache = Some(Cache {
            data: last.clone(),
            time: now,
            blocked_until: now.saturating_add(backoff),
        });
        last
    }
}
