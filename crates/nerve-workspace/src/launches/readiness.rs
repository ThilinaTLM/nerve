//! Decides when a launch is ready: its output matches, prints a URL, or a URL answers.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use nerve_compat::regex::BoundedRegex;
use nerve_compat::utf16;
use regex::Regex;
use tokio::sync::watch;
use tokio::time::Instant;

use crate::ServiceError;
use crate::process_host::probe;

/// Matching looks at the end of the output only.
const WINDOW_UNITS: usize = 256 * 1024;
const MATCH_LIMIT: Duration = Duration::from_secs(1);
const PROBE_LIMIT: Duration = Duration::from_millis(500);
const PROBE_PAUSE: Duration = Duration::from_millis(100);

static URL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"(?i)https?://[^\s)'"]+"#).ok());

#[derive(Clone, Debug, Default)]
pub(super) struct ReadinessRequest {
    pub url: Option<String>,
    pub on_url: bool,
    pub pattern: Option<String>,
    pub timeout: Duration,
}

/// The output of one launch, as readiness sees it.
#[derive(Clone)]
pub(super) struct Feed(Arc<watch::Sender<String>>);

impl Feed {
    pub(super) fn new() -> Self {
        Self(Arc::new(watch::Sender::new(String::new())))
    }

    pub(super) fn capture(&self, text: &str) {
        self.0.send_modify(|output| {
            output.push_str(text);
            // Bytes are never fewer than UTF-16 units.
            if output.len() > WINDOW_UNITS {
                let length = utf16::len(output);
                if length > WINDOW_UNITS {
                    let cut = utf16::byte_offset(output, length - WINDOW_UNITS);
                    output.drain(..cut);
                }
            }
        });
    }

    pub(super) fn subscribe(&self) -> watch::Receiver<String> {
        self.0.subscribe()
    }
}

fn matched(
    request: &ReadinessRequest,
    pattern: Option<&BoundedRegex>,
    output: &str,
) -> Result<Option<String>, ServiceError> {
    if request.on_url
        && let Some(url) = URL.as_ref().and_then(|regex| regex.find(output))
        && !url.as_str().ends_with(':')
    {
        return Ok(Some(url.as_str().to_owned()));
    }
    let Some(pattern) = pattern else {
        return Ok(None);
    };
    let captures = pattern
        .captures(output)
        .map_err(|error| ServiceError::internal(error.to_string()))?;
    Ok(captures
        .and_then(|captures| captures.groups.into_iter().next().flatten())
        .filter(|text| !text.is_empty()))
}

async fn answering(url: Option<&str>) -> String {
    let Some(url) = url else {
        return std::future::pending().await;
    };
    loop {
        if probe(url, PROBE_LIMIT).await {
            return url.to_owned();
        }
        tokio::time::sleep(PROBE_PAUSE).await;
    }
}

/// What made the launch ready, or `None` at the timeout or when the launch is gone.
pub(super) async fn wait(
    mut output: watch::Receiver<String>,
    request: &ReadinessRequest,
) -> Result<Option<String>, ServiceError> {
    let pattern = request
        .pattern
        .as_deref()
        .filter(|pattern| !pattern.is_empty())
        .map(|pattern| BoundedRegex::new(pattern, "i", MATCH_LIMIT))
        .transpose()
        .map_err(|error| ServiceError::internal(error.to_string()))?;
    let deadline = Instant::now() + request.timeout;
    let found = matched(request, pattern.as_ref(), &output.borrow_and_update())?;
    if found.is_some() {
        return Ok(found);
    }
    let url = answering(request.url.as_deref());
    tokio::pin!(url);
    loop {
        tokio::select! {
            url = &mut url => return Ok(Some(url)),
            changed = output.changed() => {
                if changed.is_err() {
                    return Ok(None);
                }
                let found = matched(request, pattern.as_ref(), &output.borrow_and_update())?;
                if found.is_some() {
                    return Ok(found);
                }
            }
            () = tokio::time::sleep_until(deadline) => return Ok(None),
        }
    }
}
