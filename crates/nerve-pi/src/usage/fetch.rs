//! The cached request of one usage endpoint: 30 s in memory and in `<name>-usage.json`
//! (age by modification time), and `<name>-usage.lock` as a backoff that other processes
//! honor too. The last good snapshot is served when a request fails.
//!
//! Port of `domains/usage/cached-usage-fetch.ts`; the files are the released ones.

use super::parse::{Usage, UsageProvider};
use crate::ids::now_ms;
use nerve_compat::{date, json as compat_json, text};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const API_TIMEOUT: Duration = Duration::from_secs(5);
const RATE_LIMIT_BACKOFF: u64 = 30_000;
const CACHE_MAX_AGE: u64 = 30_000;
const LOCK_MAX_AGE: u64 = 10_000;

pub(super) struct Request {
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    /// Off: a redirect is an error.
    pub follow_redirects: bool,
}

pub(super) enum Reply {
    Success(String),
    /// Milliseconds to wait.
    RateLimited(u64),
    Error,
}

fn retry_after(header: &str, now: u64) -> Option<u64> {
    let header = text::trim(header);
    if !header.is_empty() && header.bytes().all(|byte| byte.is_ascii_digit()) {
        return header
            .parse::<u64>()
            .ok()
            .filter(|seconds| *seconds > 0)
            .map(|seconds| seconds.saturating_mul(1000));
    }
    let at = date::parse(header)?.epoch_ms(0);
    u64::try_from(at)
        .ok()?
        .checked_sub(now)
        .filter(|ms| *ms > 0)
}

pub(super) async fn get(request: Request) -> Reply {
    let Ok(builder) = nerve_net::client::builder() else {
        return Reply::Error;
    };
    let builder = if request.follow_redirects {
        builder
    } else {
        builder.redirect(reqwest::redirect::Policy::none())
    };
    let Ok(client) = builder.timeout(API_TIMEOUT).build() else {
        return Reply::Error;
    };
    let mut get = client.get(request.url);
    for (name, value) in request.headers {
        get = get.header(name, value);
    }
    let Ok(response) = get.send().await else {
        return Reply::Error;
    };
    let status = response.status();
    if status.is_success() {
        return response.text().await.map_or(Reply::Error, Reply::Success);
    }
    if status.as_u16() != 429 {
        return Reply::Error;
    }
    let header = response.headers().get("retry-after");
    let wait = header
        .and_then(|header| header.to_str().ok())
        .and_then(|header| retry_after(header, now_ms()));
    Reply::RateLimited(wait.unwrap_or(RATE_LIMIT_BACKOFF))
}

fn modified_ms(path: &Path) -> Option<u64> {
    let modified: SystemTime = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(modified.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64)
}

/// When the backoff of the lock file ends, if it is still running. An unreadable file
/// counts from its modification time.
fn read_lock(path: &Path, now: u64) -> Option<u64> {
    let until = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let until = match until {
        Some(lock) => lock["blockedUntil"].as_f64()? as u64,
        None => modified_ms(path)? + LOCK_MAX_AGE,
    };
    (until > now).then_some(until)
}

/// Best effort, like the cache file.
fn write_file(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, text);
}

fn write_lock(path: &Path, until: u64) {
    write_file(path, &json!({ "blockedUntil": until }).to_string());
}

/// An outdated or foreign file counts as missing.
fn read_cache(path: &Path, provider: UsageProvider) -> Option<(Usage, u64)> {
    let usage: Usage = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    (usage.provider == provider).then(|| Some((usage, modified_ms(path)?)))?
}

struct Entry {
    data: Option<Usage>,
    time: u64,
    blocked_until: u64,
}

/// The memory of one provider's fetches.
pub(super) struct Cache {
    provider: UsageProvider,
    json: PathBuf,
    lock: PathBuf,
    entry: Option<Entry>,
}

impl Cache {
    pub(super) fn new(directory: &Path, provider: UsageProvider) -> Cache {
        let name = provider.cache_name();
        Cache {
            provider,
            json: directory.join(format!("{name}-usage.json")),
            lock: directory.join(format!("{name}-usage.lock")),
            entry: None,
        }
    }

    pub(super) async fn fetch(
        &mut self,
        request: Request,
        parse: impl Fn(&str) -> Option<Usage>,
    ) -> Option<Usage> {
        let now = now_ms();
        if let Some(entry) = &self.entry
            && now.saturating_sub(entry.time) < CACHE_MAX_AGE
            && entry.blocked_until <= now
        {
            return entry.data.clone();
        }
        let stored = read_cache(&self.json, self.provider);
        if let Some((data, time)) = &stored
            && now.saturating_sub(*time) < CACHE_MAX_AGE
        {
            self.entry = Some(Entry {
                data: Some(data.clone()),
                time: *time,
                blocked_until: 0,
            });
            return Some(data.clone());
        }
        let known = self
            .entry
            .as_ref()
            .and_then(|entry| entry.data.clone())
            .or_else(|| stored.map(|stored| stored.0));
        if self
            .entry
            .as_ref()
            .is_some_and(|entry| entry.blocked_until > now)
        {
            return known;
        }
        if let Some(until) = read_lock(&self.lock, now) {
            self.entry = Some(Entry {
                data: known.clone(),
                time: now,
                blocked_until: until,
            });
            return known;
        }
        write_lock(&self.lock, now + LOCK_MAX_AGE);
        let (data, backoff) = match get(request).await {
            Reply::Success(body) => match parse(&body) {
                Some(data) => (Some(data), None),
                None => (None, Some(RATE_LIMIT_BACKOFF)),
            },
            Reply::RateLimited(wait) => (None, Some(wait)),
            Reply::Error => (None, Some(RATE_LIMIT_BACKOFF)),
        };
        if let Some(backoff) = backoff {
            let until = now.saturating_add(backoff);
            write_lock(&self.lock, until);
            self.entry = Some(Entry {
                data: known.clone(),
                time: now,
                blocked_until: until,
            });
            return known;
        }
        if let Some(data) = &data
            && let Ok(text) = compat_json::stringify(data)
        {
            write_file(&self.json, &text);
        }
        self.entry = Some(Entry {
            data: data.clone(),
            time: now,
            blocked_until: 0,
        });
        data
    }
}
