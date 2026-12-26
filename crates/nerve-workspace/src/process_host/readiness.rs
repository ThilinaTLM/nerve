//! Waiting until a background command reports that it is ready.

use std::time::Duration;

use nerve_compat::regex::BoundedRegex;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::{BackgroundCommand, ProcessHost};
use crate::ServiceError;

const LIMIT: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(100);
const PROBE: Duration = Duration::from_secs(1);
/// A pattern from the model must not hang the host.
const MATCH_LIMIT: Duration = Duration::from_secs(1);

#[derive(Clone, Debug)]
pub enum Readiness {
    /// An ECMAScript pattern over the captured output, case sensitive.
    Pattern(String),
    /// Any response from this URL.
    Url(String),
    /// Any response from the first URL the output mentions.
    DetectedUrl,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReadinessStatus {
    Ready,
    TimedOut,
    Exited,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReadinessResult {
    pub status: ReadinessStatus,
    pub url: Option<String>,
}

/// The first `http(s)://` run without whitespace or an ANSI escape.
pub(super) fn detect_url(output: &str) -> Option<&str> {
    let mut from = 0;
    while let Some(found) = output[from..].find("http") {
        let start = from + found;
        let rest = &output[start..];
        let scheme = ["http://", "https://"]
            .iter()
            .find(|scheme| rest.starts_with(*scheme));
        if let Some(scheme) = scheme {
            let end = rest
                .find(|c: char| nerve_compat::text::is_whitespace(c) || c == '\u{1b}')
                .unwrap_or(rest.len());
            if end > scheme.len() {
                return Some(&rest[..end]);
            }
        }
        from = start + 4;
    }
    None
}

/// Whether anything answers. A local server must not be asked through a proxy.
pub(crate) async fn probe(url: &str, limit: Duration) -> bool {
    let Ok(client) = nerve_net::client() else {
        return false;
    };
    tokio::time::timeout(limit, client.get(url).send())
        .await
        .is_ok_and(|response| response.is_ok())
}

impl ProcessHost {
    /// Waits at most 60 s. Not becoming ready leaves the command running; cancellation
    /// and errors stop it.
    pub async fn await_readiness(
        &self,
        command: &BackgroundCommand,
        ready: &Readiness,
        timeout: Option<Duration>,
        cancel: &CancellationToken,
    ) -> Result<ReadinessResult, ServiceError> {
        let result = wait(command, ready, timeout, cancel).await;
        if result.is_err() {
            let _ = command.cancel().await;
        }
        result
    }
}

async fn wait(
    command: &BackgroundCommand,
    ready: &Readiness,
    timeout: Option<Duration>,
    cancel: &CancellationToken,
) -> Result<ReadinessResult, ServiceError> {
    let pattern = match ready {
        Readiness::Pattern(pattern) => Some(
            BoundedRegex::new(pattern, "", MATCH_LIMIT)
                .map_err(|error| ServiceError::internal(error.to_string()))?,
        ),
        _ => None,
    };
    let deadline = Instant::now() + timeout.unwrap_or(LIMIT).min(LIMIT);
    // As in the reference, the output is read once even when the command has already ended.
    let mut first = true;
    while Instant::now() < deadline
        && (std::mem::take(&mut first) || !command.has_settled())
        && !cancel.is_cancelled()
    {
        let output = tokio::fs::read(command.output_file())
            .await
            .unwrap_or_default();
        let output = String::from_utf8_lossy(&output);
        if let Some(pattern) = &pattern
            && pattern
                .is_match(&output)
                .map_err(|error| ServiceError::internal(error.to_string()))?
        {
            return Ok(ReadinessResult {
                status: ReadinessStatus::Ready,
                url: None,
            });
        }
        let url = match ready {
            Readiness::Url(url) => Some(url.clone()),
            Readiness::DetectedUrl => detect_url(&output).map(str::to_string),
            Readiness::Pattern(_) => None,
        };
        if let Some(url) = url
            && tokio::select! {
                answered = probe(&url, PROBE) => answered,
                () = cancel.cancelled() => false,
            }
        {
            return Ok(ReadinessResult {
                status: ReadinessStatus::Ready,
                url: Some(url),
            });
        }
        tokio::select! {
            () = tokio::time::sleep(POLL) => {}
            () = cancel.cancelled() => {}
        }
    }
    if cancel.is_cancelled() {
        command.cancel().await?;
        return Err(ServiceError::new(499, "CANCELLED", "Cancelled"));
    }
    Ok(ReadinessResult {
        status: if command.has_settled() {
            ReadinessStatus::Exited
        } else {
            ReadinessStatus::TimedOut
        },
        url: None,
    })
}
