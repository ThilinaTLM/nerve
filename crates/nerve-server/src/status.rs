//! The latest published release, for the update hint.

use std::time::{Duration, Instant};

use nerve_contracts::StatusLatestReleaseGetResult as LatestRelease;
use serde::Deserialize;
use serde_json::json;
use tokio::sync::Mutex;

const URL: &str = "https://api.github.com/repos/ThilinaTLM/nerve/releases/latest";
const CACHE_FOR: Duration = Duration::from_secs(60 * 60);
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
    published_at: String,
}

/// One request at a time, and GitHub is asked at most once an hour. A failure
/// is not remembered.
pub struct LatestReleases {
    url: String,
    cached: Mutex<Option<(Instant, LatestRelease)>>,
}

impl Default for LatestReleases {
    fn default() -> Self {
        LatestReleases::at(URL)
    }
}

impl LatestReleases {
    pub fn at(url: impl Into<String>) -> Self {
        LatestReleases {
            url: url.into(),
            cached: Mutex::default(),
        }
    }

    pub async fn latest(&self) -> anyhow::Result<LatestRelease> {
        let mut cached = self.cached.lock().await;
        if let Some((fetched, release)) = cached.as_ref()
            && fetched.elapsed() < CACHE_FOR
        {
            return Ok(release.clone());
        }
        let response = nerve_net::client::builder()?
            .build()?
            .get(&self.url)
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", "nerve-workbench-server")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .timeout(TIMEOUT)
            .send()
            .await?;
        let status = response.status();
        anyhow::ensure!(
            status.is_success(),
            "GitHub latest release request failed ({status})"
        );
        let found: GitHubRelease = serde_json::from_slice(&response.bytes().await?)?;
        let version = found.tag_name.strip_prefix('v').unwrap_or(&found.tag_name);
        let release: LatestRelease = serde_json::from_value(json!({
            "version": version,
            "releaseUrl": found.html_url,
            "publishedAt": found.published_at,
        }))?;
        *cached = Some((Instant::now(), release.clone()));
        Ok(release)
    }
}

#[cfg(test)]
#[path = "tests/status.rs"]
mod tests;
