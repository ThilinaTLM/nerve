//! Nerve's releases on GitHub, which the Android app is downloaded from.

use std::time::Duration;

use anyhow::{Context as _, Result, ensure};
use serde::Deserialize;

use crate::http::native::agent_for;

const LATEST: &str = "https://api.github.com/repos/ThilinaTLM/nerve/releases/latest";
const RELEASES: &str = "https://github.com/ThilinaTLM/nerve/releases";
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Deserialize)]
struct Release {
    tag_name: String,
}

/// The version of the latest stable release; GitHub leaves out pre-releases.
/// Blocks on the network.
pub fn latest_release() -> Result<String> {
    let mut reply = agent_for(LATEST, TIMEOUT)
        .get(LATEST)
        .header("accept", "application/vnd.github+json")
        .header("user-agent", "nerve-client")
        .call()
        .context("asking GitHub for the latest release")?;
    let status = reply.status();
    ensure!(
        status.is_success(),
        "GitHub refused the latest release ({status})"
    );
    let release: Release = serde_json::from_slice(&reply.body_mut().read_to_vec()?)?;
    let version = release.tag_name.trim_start_matches('v');
    Ok(version.to_string())
}

/// The page of a release.
pub fn release_page(version: &str) -> String {
    format!("{RELEASES}/tag/v{version}")
}

/// The Android app of a release.
pub fn release_apk(version: &str) -> String {
    format!("{RELEASES}/download/v{version}/nerve-android-{version}.apk")
}

/// Whether release `a` came after `b`. False when either is not a version of
/// a release (`1.2.3`).
pub fn is_newer(a: &str, b: &str) -> bool {
    matches!((parts(a), parts(b)), (Some(a), Some(b)) if a > b)
}

fn parts(version: &str) -> Option<[u32; 3]> {
    let parts: Result<Vec<u32>, _> = version.split('.').map(str::parse).collect();
    parts.ok()?.try_into().ok()
}

#[cfg(test)]
#[path = "tests/releases.rs"]
mod tests;
