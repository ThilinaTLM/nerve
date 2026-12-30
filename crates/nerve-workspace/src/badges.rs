//! Gets the status badges that a Markdown file shows
//! ([`nerve_contracts::badge`]). A file decides which addresses are asked for,
//! so a request goes only to public hosts, says nothing about the user, and
//! gets a small picture or nothing.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use nerve_contracts::badge::{MAX_BADGE_BYTES, is_badge_address};
use nerve_net::{GuardError, NetworkSettings, UrlGuard};
use reqwest::{Response, header, redirect};
use tokio::time::Instant;
use url::Url;

use crate::error::ServiceError;

const DEADLINE: Duration = Duration::from_secs(10);
const MAX_REDIRECTS: usize = 3;
/// How long a badge is shown before it is asked for again.
const FRESH: Duration = Duration::from_secs(5 * 60);
const MAX_KEPT: usize = 200;

const TYPES: [&str; 5] = [
    "image/svg+xml",
    "image/png",
    "image/gif",
    "image/webp",
    "image/jpeg",
];

#[derive(Debug)]
pub struct Badge {
    pub bytes: Vec<u8>,
    pub mime_type: &'static str,
}

/// Badges by address, and when they came.
type Kept = HashMap<String, (Instant, Arc<Badge>)>;

#[derive(Clone)]
pub struct Badges {
    guard: UrlGuard,
    network: NetworkSettings,
    kept: Arc<Mutex<Kept>>,
}

impl Badges {
    pub fn new(guard: UrlGuard, network: NetworkSettings) -> Self {
        Self {
            guard,
            network,
            kept: Arc::default(),
        }
    }

    pub async fn get(&self, address: &str) -> Result<Arc<Badge>, ServiceError> {
        if !is_badge_address(address) {
            return Err(ServiceError::new(
                400,
                "NOT_A_BADGE",
                "The address is not a badge's.",
            ));
        }
        if let Some((at, badge)) = self.kept().get(address)
            && at.elapsed() < FRESH
        {
            return Ok(badge.clone());
        }
        let badge = tokio::time::timeout(DEADLINE, self.fetch(address))
            .await
            .map_err(|_| failed("it took too long"))??;
        let badge = Arc::new(badge);
        let mut kept = self.kept();
        if kept.len() >= MAX_KEPT {
            kept.retain(|_, (at, _)| at.elapsed() < FRESH);
        }
        if kept.len() < MAX_KEPT {
            kept.insert(address.to_string(), (Instant::now(), badge.clone()));
        }
        Ok(badge)
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn fetch(&self, address: &str) -> Result<Badge, ServiceError> {
        let mut url = self.check(address).await?;
        for _ in 0..=MAX_REDIRECTS {
            let response = self.request(&url).await?;
            if !response.status().is_redirection() {
                return read(response).await;
            }
            let next = response
                .headers()
                .get(header::LOCATION)
                .and_then(|to| to.to_str().ok())
                .and_then(|to| url.join(to).ok())
                .ok_or_else(|| failed("its redirect leads nowhere"))?;
            url = self.check(next.as_str()).await?;
        }
        Err(failed("it redirects too often"))
    }

    /// `address` if a request may go there. A name that only a proxy can
    /// resolve is the proxy's to check.
    async fn check(&self, address: &str) -> Result<Url, ServiceError> {
        let url = Url::parse(address).map_err(|error| failed(&error.to_string()))?;
        if url.scheme() != "https" {
            return Err(failed("it is not on HTTPS"));
        }
        match self.guard.check(address, false).await {
            Ok(url) => Ok(url),
            Err(GuardError::Resolve { .. }) if self.network.proxy_for(&url).is_some() => Ok(url),
            Err(error) => Err(failed(&error.to_string())),
        }
    }

    /// One request, to no other address than the guard approved.
    async fn request(&self, url: &Url) -> Result<Response, ServiceError> {
        let mut builder = nerve_net::builder_with(self.network.clone())
            .map_err(|error| failed(&error.to_string()))?
            .redirect(redirect::Policy::none())
            .pool_max_idle_per_host(0);
        if self.network.proxy_for(url).is_none()
            && let Some(domain) = url.domain()
        {
            let addresses = self.guard.resolve(domain).await;
            let addresses: Vec<SocketAddr> = addresses
                .map_err(|error| failed(&error.to_string()))?
                .into_iter()
                .map(|ip| SocketAddr::new(ip, 0))
                .collect();
            builder = builder.resolve_to_addrs(domain, &addresses);
        }
        let client = builder
            .build()
            .map_err(|error| failed(&error.to_string()))?;
        client
            .get(url.clone())
            .header(header::USER_AGENT, "nerve/1.0")
            .header(header::ACCEPT, TYPES.join(","))
            .send()
            .await
            .map_err(|error| failed(&error.without_url().to_string()))
    }
}

async fn read(mut response: Response) -> Result<Badge, ServiceError> {
    if !response.status().is_success() {
        return Err(failed(&format!("the answer is {}", response.status())));
    }
    let mime_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| picture_type(value))
        .ok_or_else(|| failed("the answer is not a picture"))?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| failed(&error.without_url().to_string()))?
    {
        if bytes.len() + chunk.len() > MAX_BADGE_BYTES {
            return Err(failed("it is too large"));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(Badge { bytes, mime_type })
}

/// The type of picture a `content-type` names, if it can be a badge.
fn picture_type(content_type: &str) -> Option<&'static str> {
    let base = content_type.split(';').next()?.trim();
    TYPES.into_iter().find(|t| t.eq_ignore_ascii_case(base))
}

fn failed(reason: &str) -> ServiceError {
    ServiceError::new(
        502,
        "BADGE_UNAVAILABLE",
        format!("Could not get the badge: {reason}"),
    )
}

#[cfg(test)]
#[path = "tests/badges.rs"]
mod tests;
