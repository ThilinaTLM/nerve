//! The app served while the services do not exist yet or storage failed:
//! health, the lifecycle and static files. Everything else answers 503.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::from_fn_with_state;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use nerve_contracts::ServerLifecycleRetryRequest;
use serde_json::json;

use super::auth::{self, ApiGate};
use super::body;
use super::client::{ClientInfo, header_value};
use super::error::{HttpError, json_response};
use super::routes;
use super::static_files::StaticFiles;
use crate::access::service::{AccessService, RequestMeta};
use crate::lifecycle::startup::Controls;

/// A retry request names ids only.
const RETRY_LIMIT: usize = 1024 * 1024;

pub fn router(
    controls: Arc<dyn Controls>,
    gate: ApiGate,
    access: Option<Arc<AccessService>>,
    files: Arc<StaticFiles>,
) -> Router {
    let starting = controls.clone();
    let websocket = controls.clone();
    let mut router = lifecycle_routes(controls);
    // The web client resolves its session before it polls the lifecycle.
    if let Some(access) = &access {
        router = router.merge(routes::access::router(access.clone()));
    }
    router
        .route(
            "/api/{*rest}",
            axum::routing::any(move || {
                let controls = starting.clone();
                async move { starting_reply(&*controls) }
            }),
        )
        .route(
            "/ws/{*rest}",
            axum::routing::any(move |request: Request| {
                let controls = websocket.clone();
                async move {
                    // Sockets cannot be refused with a body.
                    if request.headers().contains_key(header::UPGRADE) {
                        StatusCode::SERVICE_UNAVAILABLE.into_response()
                    } else {
                        starting_reply(&*controls)
                    }
                }
            }),
        )
        .fallback_service(static_router(files, access))
        .layer(from_fn_with_state(gate, auth::require))
        .layer(axum::extract::DefaultBodyLimit::disable())
}

/// The routes that answer in every lifecycle state; also part of the full router.
pub fn lifecycle_routes(controls: Arc<dyn Controls>) -> Router {
    Router::new()
        .route(
            "/health",
            get(|State(c): State<Arc<dyn Controls>>| async move { ok(&c.lifecycle().health()) }),
        )
        .route(
            "/api/health",
            get(|State(c): State<Arc<dyn Controls>>| async move { ok(&c.lifecycle().health()) }),
        )
        .route(
            "/api/lifecycle",
            get(|State(c): State<Arc<dyn Controls>>| async move {
                reply(StatusCode::OK, &c.lifecycle().get())
            }),
        )
        .route("/api/lifecycle/retry", post(retry))
        .route(
            "/api/lifecycle/rollback",
            post(|State(c): State<Arc<dyn Controls>>| async move {
                match c.clone().rollback() {
                    Some(next) => reply(StatusCode::ACCEPTED, &next),
                    None => refused(
                        &*c,
                        "LIFECYCLE_NOT_ROLLBACKABLE",
                        "The failed upgrade cannot be rolled back.",
                    ),
                }
            }),
        )
        .with_state(controls)
}

/// Static files for every other `GET`.
pub fn static_router(files: Arc<StaticFiles>, access: Option<Arc<AccessService>>) -> Router {
    Router::new().fallback(move |request: Request| {
        let files = files.clone();
        let access = access.clone();
        // The body is not `Sync`, so only the head is kept across awaits.
        let (request, _) = request.into_parts();
        async move {
            if request.method != Method::GET && request.method != Method::HEAD {
                return (StatusCode::NOT_FOUND, "404 Not Found").into_response();
            }
            if let Some(access) = &access
                && let Some(redirect) = token_link(access, &request).await
            {
                return redirect;
            }
            let brotli = request
                .headers
                .get(header::ACCEPT_ENCODING)
                .and_then(|value| value.to_str().ok())
                .is_some_and(|value| {
                    value
                        .split(',')
                        .any(|item| item.split(';').next().map(str::trim) == Some("br"))
                });
            files.serve(request.uri.path(), brotli).await
        }
    })
}

/// `?token=` on a page: pair with a cookie and drop the token from the URL.
async fn token_link(access: &AccessService, request: &Parts) -> Option<Response> {
    let (token, rest) = split_token(request.uri.query()?)?;
    let client = request.extensions.get::<ClientInfo>()?.clone();
    let user_agent = header_value(&request.headers, header::USER_AGENT.as_str());
    let meta = RequestMeta {
        client: &client,
        user_agent: user_agent.as_deref(),
    };
    let issued = access.redeem_link(&token, meta).await?;
    let mut location = request.uri.path().to_owned();
    // `//host` would be another origin.
    while location.starts_with("//") {
        location.remove(0);
    }
    if !rest.is_empty() {
        location.push('?');
        location.push_str(&rest);
    }
    let mut response = StatusCode::FOUND.into_response();
    let headers = response.headers_mut();
    headers.insert(header::LOCATION, HeaderValue::from_str(&location).ok()?);
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&issued.cookie?).ok()?,
    );
    Some(response)
}

/// The `token` parameter and the query without it.
fn split_token(query: &str) -> Option<(String, String)> {
    let mut rest = url::form_urlencoded::Serializer::new(String::new());
    let mut token = None;
    for (name, value) in url::form_urlencoded::parse(query.as_bytes()) {
        if name == "token" {
            token.get_or_insert(value.into_owned());
        } else {
            rest.append_pair(&name, &value);
        }
    }
    let token = token.filter(|token| !token.is_empty())?;
    Some((token, rest.finish()))
}

async fn retry(State(controls): State<Arc<dyn Controls>>, request: Body) -> Response {
    let invalid = || {
        HttpError::new(
            StatusCode::BAD_REQUEST,
            "INVALID_REQUEST",
            "Invalid lifecycle retry request.",
        )
    };
    let bytes = match body::read(request, Some(RETRY_LIMIT), invalid()).await {
        Ok(bytes) => bytes,
        Err(error) => return error.into_response(),
    };
    let text = String::from_utf8_lossy(&bytes);
    let text = if text.trim().is_empty() {
        "{}"
    } else {
        &text
    };
    // The schema, not only the types: unknown keys and an empty list fail.
    let value = serde_json::from_str::<serde_json::Value>(text).ok();
    let parsed = value.and_then(|v| nerve_contracts::decode::<ServerLifecycleRetryRequest>(&v).ok());
    let Some(parsed) = parsed else {
        return invalid().into_response();
    };
    let discard = parsed.discard_ids.unwrap_or_default();
    let known = controls
        .lifecycle()
        .get()
        .failure
        .and_then(|failure| failure.discardable)
        .unwrap_or_default();
    if discard.iter().any(|id| known.iter().all(|k| &k.id != id)) {
        return refused(
            &*controls,
            "UNKNOWN_DISCARDABLE",
            "Only items reported by the failure can be discarded.",
        );
    }
    match controls.clone().retry(discard) {
        Some(next) => reply(StatusCode::ACCEPTED, &next),
        None => refused(
            &*controls,
            "LIFECYCLE_NOT_RETRYABLE",
            "The server is not in a retryable failed state.",
        ),
    }
}

fn ok(value: &serde_json::Value) -> Response {
    json_response(StatusCode::OK, value)
}

fn reply(status: StatusCode, value: &impl serde::Serialize) -> Response {
    match serde_json::to_value(value) {
        Ok(value) => json_response(status, &value),
        Err(error) => HttpError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "INTERNAL_ERROR",
            error.to_string(),
        )
        .into_response(),
    }
}

fn refused(controls: &dyn Controls, code: &str, message: &str) -> Response {
    reply(
        StatusCode::CONFLICT,
        &json!({
            "error": { "code": code, "message": message },
            "lifecycle": controls.lifecycle().get(),
        }),
    )
}

fn starting_reply(controls: &dyn Controls) -> Response {
    reply(
        StatusCode::SERVICE_UNAVAILABLE,
        &json!({ "error": "starting", "lifecycle": controls.lifecycle().get() }),
    )
}

#[cfg(test)]
#[path = "tests/boot.rs"]
mod tests;
