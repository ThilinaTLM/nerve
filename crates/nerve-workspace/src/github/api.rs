//! GitHub over HTTP with the token `gh` holds.

use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use futures::future::{BoxFuture, FutureExt, Shared};
use nerve_git::cli::{GitError, GitWorkflowError};
use nerve_git::lanes::{GitCtx, GitLanes};
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderMap, IF_NONE_MATCH};
use reqwest::{Method, StatusCode};
use serde_json::Value;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::git::Error;

const API: &str = "https://api.github.com";
/// The only host a parsed remote has.
pub const HOSTNAME: &str = "github.com";
const TIMEOUT: Duration = Duration::from_secs(20);
const TOKEN_TTL: Duration = Duration::from_secs(5 * 60);
const EXPIRED: &str = "GitHub authentication expired. Run `gh auth refresh` or `gh auth login`.";

/// Reads the token of a host, as `gh auth token` prints it.
pub type TokenProvider = Arc<
    dyn Fn(String, CancellationToken) -> BoxFuture<'static, Result<String, String>> + Send + Sync,
>;

type TokenRequest = Shared<BoxFuture<'static, Result<String, GitWorkflowError>>>;

/// A request that failed; `rate_limit` holds the headers of a rate limit.
#[derive(Clone, Debug)]
pub struct ApiFailure {
    pub error: Error,
    pub rate_limit: Option<HeaderMap>,
}

impl From<ApiFailure> for Error {
    fn from(failure: ApiFailure) -> Self {
        failure.error
    }
}

impl From<Error> for ApiFailure {
    fn from(error: Error) -> Self {
        Self {
            error,
            rate_limit: None,
        }
    }
}

impl From<GitError> for ApiFailure {
    fn from(error: GitError) -> Self {
        Error::from(error).into()
    }
}

fn refused(status: u16, code: &str, message: &str) -> ApiFailure {
    Error::workflow(status, code, message).into()
}

/// A conditional read.
pub enum Probe {
    NotModified {
        headers: HeaderMap,
    },
    Changed {
        etag: Option<String>,
        body: Value,
        headers: HeaderMap,
    },
}

#[derive(Default)]
struct Call<'a> {
    method: Method,
    body: Option<Value>,
    conditional: bool,
    etag: Option<&'a str>,
}

#[derive(Default)]
struct Tokens {
    cached: Option<(String, Instant)>,
    pending: Option<(u64, TokenRequest)>,
    requests: u64,
}

struct Inner {
    base: String,
    lanes: GitLanes,
    tokens: Mutex<Tokens>,
    provider: TokenProvider,
    http: OnceLock<Result<reqwest::Client, String>>,
    closed: CancellationToken,
}

#[derive(Clone)]
pub struct GithubApi {
    inner: Arc<Inner>,
}

impl GithubApi {
    /// `base` is `None` for the real API.
    pub fn new(lanes: GitLanes, provider: TokenProvider, base: Option<String>) -> Self {
        Self {
            inner: Arc::new(Inner {
                base: base.unwrap_or_else(|| API.to_string()),
                lanes,
                tokens: Mutex::default(),
                provider,
                http: OnceLock::new(),
                closed: CancellationToken::new(),
            }),
        }
    }

    fn tokens(&self) -> std::sync::MutexGuard<'_, Tokens> {
        self.inner
            .tokens
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn client(&self) -> Result<&reqwest::Client, ApiFailure> {
        self.inner
            .http
            .get_or_init(|| nerve_net::client().map_err(|error| error.to_string()))
            .as_ref()
            .map_err(|_| unreachable_api())
    }

    /// One acquisition is shared by the requests waiting for it; none of them
    /// owns it, so that a cancelled one does not fail the others.
    fn token(&self) -> Result<TokenRequest, ApiFailure> {
        if self.inner.closed.is_cancelled() {
            return Err(Error::from(GitError::Cancelled).into());
        }
        let mut tokens = self.tokens();
        if let Some((token, until)) = &tokens.cached
            && *until > Instant::now()
        {
            let token = token.clone();
            return Ok(async move { Ok(token) }.boxed().shared());
        }
        if let Some((_, pending)) = &tokens.pending {
            return Ok(pending.clone());
        }
        tokens.requests += 1;
        let id = tokens.requests;
        let this = self.clone();
        let task = tokio::spawn(async move {
            let cancel = this.inner.closed.clone();
            let result = (this.inner.provider)(HOSTNAME.to_string(), cancel).await;
            let result = acquired(result);
            let mut tokens = this.tokens();
            if let Ok(token) = &result {
                tokens.cached = Some((token.clone(), Instant::now() + TOKEN_TTL));
            }
            if tokens
                .pending
                .as_ref()
                .is_some_and(|(owner, _)| *owner == id)
            {
                tokens.pending = None;
            }
            result
        });
        let pending = async move { task.await.unwrap_or_else(|_| Err(authentication_missing())) }
            .boxed()
            .shared();
        tokens.pending = Some((id, pending.clone()));
        Ok(pending)
    }

    async fn wait_token(&self, cancel: &CancellationToken) -> Result<String, ApiFailure> {
        let token = self.token()?;
        tokio::select! {
            biased;
            () = cancel.cancelled() => Err(Error::from(GitError::Cancelled).into()),
            token = token => token.map_err(|error| Error::from(GitError::from(error)).into()),
        }
    }

    /// Fails unless `gh` has a token.
    pub async fn authenticate(&self, cancel: &CancellationToken) -> Result<(), ApiFailure> {
        self.wait_token(cancel).await.map(drop)
    }

    pub async fn graphql(
        &self,
        ctx: &GitCtx,
        query: &str,
        variables: Value,
    ) -> Result<Value, ApiFailure> {
        let call = Call {
            method: Method::POST,
            body: Some(serde_json::json!({ "query": query, "variables": variables })),
            ..Call::default()
        };
        let envelope = match self.request(ctx, "/graphql", call).await? {
            Probe::Changed { body, .. } => body,
            Probe::NotModified { .. } => Value::Null,
        };
        graphql_data(envelope)
    }

    pub async fn rest(
        &self,
        ctx: &GitCtx,
        path: &str,
        method: Method,
        body: Option<Value>,
    ) -> Result<Value, ApiFailure> {
        let call = Call {
            method,
            body,
            ..Call::default()
        };
        match self.request(ctx, path, call).await? {
            Probe::Changed { body, .. } => Ok(body),
            Probe::NotModified { .. } => Ok(Value::Null),
        }
    }

    pub async fn get(&self, ctx: &GitCtx, path: &str) -> Result<Value, ApiFailure> {
        self.rest(ctx, path, Method::GET, None).await
    }

    pub async fn probe(
        &self,
        ctx: &GitCtx,
        path: &str,
        etag: Option<&str>,
    ) -> Result<Probe, ApiFailure> {
        let call = Call {
            conditional: true,
            etag,
            ..Call::default()
        };
        self.request(ctx, path, call).await
    }

    async fn request(&self, ctx: &GitCtx, path: &str, call: Call<'_>) -> Result<Probe, ApiFailure> {
        let url = format!("{}{path}", self.inner.base);
        let cancel = ctx.cancel.child_token();
        let work = self.inner.lanes.with_network_permit(ctx, async |_| {
            for attempt in 0..2 {
                let token = self.wait_token(&cancel).await?;
                let answer = tokio::time::timeout(TIMEOUT, self.send(&url, &call, &token, attempt));
                let answer = tokio::select! {
                    biased;
                    () = cancel.cancelled() => return Err(Error::from(GitError::Cancelled).into()),
                    answer = answer => answer,
                };
                match answer {
                    Err(_) => {
                        return Err(refused(
                            503,
                            "GH_API_UNAVAILABLE",
                            "GitHub API request timed out.",
                        ));
                    }
                    Ok(Ok(Some(probe))) => return Ok(probe),
                    // The token expired: read it again, once.
                    Ok(Ok(None)) => self.tokens().cached = None,
                    Ok(Err(failure)) => return Err(failure),
                }
            }
            Err(refused(401, "GH_AUTH_REQUIRED", EXPIRED))
        });
        tokio::select! {
            biased;
            () = self.inner.closed.cancelled() => Err(Error::from(GitError::Cancelled).into()),
            result = work => result,
        }
    }

    /// `None` asks for another attempt with a new token.
    async fn send(
        &self,
        url: &str,
        call: &Call<'_>,
        token: &str,
        attempt: u32,
    ) -> Result<Option<Probe>, ApiFailure> {
        let mut request = self
            .client()?
            .request(call.method.clone(), url)
            .header(ACCEPT, "application/vnd.github+json")
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .header(CONTENT_TYPE, "application/json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(etag) = call.etag.filter(|etag| !etag.is_empty()) {
            request = request.header(IF_NONE_MATCH, etag);
        }
        if let Some(body) = &call.body {
            request = request.body(body.to_string());
        }
        let response = request.send().await.map_err(|_| unreachable_api())?;
        let status = response.status();
        let headers = response.headers().clone();
        if status == StatusCode::UNAUTHORIZED && attempt == 0 {
            return Ok(None);
        }
        if call.conditional && status == StatusCode::NOT_MODIFIED {
            return Ok(Some(Probe::NotModified { headers }));
        }
        let exhausted = headers
            .get("x-ratelimit-remaining")
            .is_some_and(|value| value.as_bytes() == b"0");
        match status.as_u16() {
            429 => {}
            403 if exhausted || headers.contains_key("retry-after") => {}
            403 => {
                let text = response.text().await.map_err(|_| unreachable_api())?;
                let text = text.to_lowercase();
                if !text.contains("secondary rate limit") && !text.contains("rate limit exceeded") {
                    return Err(status_failure(403, false));
                }
            }
            _ if !status.is_success() => return Err(status_failure(status.as_u16(), exhausted)),
            _ => {
                let etag = headers
                    .get("etag")
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_string);
                let body = response.bytes().await.map_err(|_| unreachable_api())?;
                let body = serde_json::from_slice(&body).map_err(|_| unreachable_api())?;
                return Ok(Some(Probe::Changed {
                    etag,
                    body,
                    headers,
                }));
            }
        }
        let mut failure = refused(
            429,
            "GH_RATE_LIMITED",
            "GitHub updates paused by rate limiting.",
        );
        failure.rate_limit = Some(headers);
        Err(failure)
    }

    /// Cancels requests and forgets the tokens.
    pub async fn close(&self) {
        self.inner.closed.cancel();
        let pending = self.tokens().pending.take();
        if let Some((_, pending)) = pending {
            let _ = pending.await;
        }
        self.tokens().cached = None;
    }
}

fn authentication_missing() -> GitWorkflowError {
    GitWorkflowError::new(
        401,
        "GH_AUTH_REQUIRED",
        "Not authenticated. Run `gh auth login`.",
    )
}

/// What `gh` answered, as a token or the reason there is none.
fn acquired(result: Result<String, String>) -> Result<String, GitWorkflowError> {
    let message = match result {
        Ok(token) => {
            let token = nerve_compat::text::trim(&token);
            if !token.is_empty() {
                return Ok(token.to_string());
            }
            "GitHub CLI returned an empty token.".to_string()
        }
        Err(message) => message,
    };
    if is_missing_executable(&message) || message.to_lowercase().contains("not found") {
        return Err(GitWorkflowError::new(
            503,
            "GH_CLI_UNAVAILABLE",
            "GitHub CLI (gh) is not installed.",
        ));
    }
    Err(authentication_missing())
}

pub(crate) fn is_missing_executable(message: &str) -> bool {
    let message = message.to_lowercase();
    [
        "enoent",
        "not recognized",
        "os error 2",
        "no such file or directory",
    ]
    .iter()
    .any(|sign| message.contains(sign))
}

fn unreachable_api() -> ApiFailure {
    refused(503, "GH_API_UNAVAILABLE", "Could not reach the GitHub API.")
}

fn status_failure(status: u16, exhausted: bool) -> ApiFailure {
    match status {
        401 => refused(401, "GH_AUTH_REQUIRED", EXPIRED),
        403 if exhausted => refused(
            403,
            "GH_RATE_LIMITED",
            "GitHub API rate limit exceeded. Try again later.",
        ),
        403 => refused(
            403,
            "GH_FORBIDDEN",
            "GitHub denied this operation. Check the token permissions.",
        ),
        404 => refused(404, "GH_NOT_FOUND", "GitHub resource not found."),
        409 | 422 => refused(
            409,
            "GH_CONFLICT",
            "GitHub rejected the operation because the pull request changed or cannot be merged.",
        ),
        500.. => refused(
            503,
            "GH_API_UNAVAILABLE",
            "GitHub API is temporarily unavailable.",
        ),
        _ => refused(400, "GH_API_FAILED", "GitHub rejected the request."),
    }
}

/// The data of a GraphQL answer, or why there is none.
fn graphql_data(mut envelope: Value) -> Result<Value, ApiFailure> {
    let errors = envelope.get("errors").and_then(Value::as_array).cloned();
    let failed = errors.as_ref().is_some_and(|errors| !errors.is_empty());
    if !failed && let Some(data) = envelope.get_mut("data") {
        return Ok(data.take());
    }
    let detail = errors.map_or_else(String::new, |errors: Vec<Value>| {
        let messages: Vec<&str> = errors
            .iter()
            .filter_map(|error| error.get("message")?.as_str())
            .map(nerve_compat::text::trim)
            .filter(|message| !message.is_empty())
            .collect();
        nerve_compat::utf16::slice(&messages.join("; "), 0, Some(500))
    });
    let lower = detail.to_lowercase();
    if ["a pullrequest", "an issue", "a repository"]
        .iter()
        .any(|kind| lower.contains(&format!("could not resolve to {kind}")))
    {
        return Err(refused(404, "GH_NOT_FOUND", "GitHub resource not found."));
    }
    let message = if detail.is_empty() {
        "GitHub returned an invalid GraphQL response."
    } else {
        &detail
    };
    Err(refused(502, "GH_GRAPHQL_FAILED", message))
}

#[cfg(test)]
#[path = "tests/api.rs"]
mod tests;
