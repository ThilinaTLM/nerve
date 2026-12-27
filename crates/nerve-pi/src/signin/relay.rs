//! Port of `domains/auth/oauth-loopback-relay.ts`. When the browser is on another machine,
//! the user pastes the address it was redirected to, and this replays that one request to
//! the callback listener on this machine.

use nerve_compat::{text, utf16};
use std::collections::BTreeSet;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use url::Url;

const MAX_REDIRECT_URL_LENGTH: usize = 8_192;
const RELAY_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, thiserror::Error)]
pub enum RelayError {
    #[error("{0}")]
    Invalid(String),
    /// The request to the listener failed, took too long or was cancelled.
    #[error("{0}")]
    Request(String),
}

fn invalid(message: &str) -> RelayError {
    RelayError::Invalid(message.to_owned())
}

/// The callback named by an authorization URL the provider sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayTarget {
    pub redirect_uri: String,
    pub state: String,
}

fn parse(value: &str) -> Option<Url> {
    if value.is_empty() || utf16::len(value) > MAX_REDIRECT_URL_LENGTH {
        return None;
    }
    Url::parse(value).ok()
}

fn is_loopback_callback(url: &Url) -> bool {
    url.scheme() == "http"
        && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
        && url.port().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none_or(str::is_empty)
}

fn values(url: &Url, name: &str) -> Vec<String> {
    url.query_pairs()
        .filter(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
        .collect()
}

fn only(url: &Url, name: &str) -> Option<String> {
    let mut found = values(url, name);
    (found.len() == 1).then(|| found.remove(0))
}

/// `None` for a URL without exactly one loopback `redirect_uri` and one `state`.
pub fn derive_target(authorization_url: &str) -> Option<RelayTarget> {
    let authorization = parse(authorization_url)?;
    let redirect_uri = only(&authorization, "redirect_uri")?;
    let state = only(&authorization, "state").filter(|state| !state.is_empty())?;
    let redirect = parse(&redirect_uri).filter(is_loopback_callback)?;
    Some(RelayTarget {
        redirect_uri: redirect.into(),
        state,
    })
}

/// The pasted redirect, if it is the one the target expects.
pub fn validate_redirect(target: &RelayTarget, pasted: &str) -> Result<Url, RelayError> {
    let expected = parse(&target.redirect_uri);
    let actual = parse(text::trim(pasted));
    let (Some(expected), Some(actual)) = (expected.filter(is_loopback_callback), actual) else {
        return Err(invalid(
            "OAuth redirect target is not a loopback HTTP callback.",
        ));
    };
    if !is_loopback_callback(&actual) {
        return Err(invalid(
            "OAuth redirect must be a loopback HTTP callback URL.",
        ));
    }
    if actual.host_str() != expected.host_str()
        || actual.port() != expected.port()
        || actual.path() != expected.path()
    {
        return Err(invalid(
            "OAuth redirect does not match the expected callback target.",
        ));
    }
    let mut seen = BTreeSet::new();
    for (name, _) in expected.query_pairs() {
        if seen.insert(name.to_string()) && values(&expected, &name) != values(&actual, &name) {
            return Err(RelayError::Invalid(format!(
                "OAuth redirect does not preserve callback parameter {name}."
            )));
        }
    }
    if only(&actual, "state").as_deref() != Some(target.state.as_str()) {
        return Err(invalid(
            "OAuth redirect state does not match the active login.",
        ));
    }
    let codes = values(&actual, "code").len();
    let errors = values(&actual, "error").len();
    if codes + errors != 1 {
        return Err(invalid(
            "OAuth redirect must contain exactly one authorization code or error.",
        ));
    }
    Ok(actual)
}

/// Sends one GET to the validated callback and returns its status. Redirects are not
/// followed and no proxy is used, so this cannot reach anything else.
pub async fn relay(
    target: &RelayTarget,
    pasted: &str,
    cancel: CancellationToken,
) -> Result<u16, RelayError> {
    let mut url = validate_redirect(target, pasted)?;
    // No name is resolved. Libraries advertise `localhost` but listen on IPv4.
    if url.host_str() == Some("localhost") {
        url.set_host(Some("127.0.0.1"))
            .map_err(|error| RelayError::Request(error.to_string()))?;
    }
    let failed = |error: &dyn std::fmt::Display| RelayError::Request(error.to_string());
    let client = nerve_net::client::builder()
        .map_err(|error| failed(&error))?
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(RELAY_TIMEOUT)
        .build()
        .map_err(|error| failed(&error))?;
    let request = client
        .get(url)
        .header("accept", "text/html, application/xhtml+xml")
        .send();
    let response = tokio::select! {
        () = cancel.cancelled() => return Err(failed(&"The request was cancelled.")),
        response = request => response.map_err(|error| failed(&error))?,
    };
    Ok(response.status().as_u16())
}

#[cfg(test)]
#[path = "tests/relay.rs"]
mod tests;
