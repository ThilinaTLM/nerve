//! The credential check of `/api/*`, shared by the boot and the full router.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderValue, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use super::client::{ClientInfo, ConnInfo};
use super::error::HttpError;
use crate::access::cookies;
use crate::access::gate::{AccessGate, Admitted, GateRequest, Principal, Via};
use crate::http::host::is_loopback_address;

/// The bearer that replaces a rotated one.
const ROTATION_HEADER: &str = "x-nerve-credential";

#[derive(Clone)]
pub enum ApiGate {
    Gate(Arc<AccessGate>),
    /// A home without a usable token: only this machine may look at it.
    LoopbackOnly,
}

/// Who called, for handlers: `None` only on a public route.
#[derive(Debug, Clone)]
pub struct Caller(pub Option<Principal>);

/// Routes that authorize themselves: pairing and the session probe.
fn is_public(method: &str, path: &str) -> bool {
    matches!(
        (method, path),
        ("GET", "/api/access/session") | ("POST", "/api/access/pair")
    )
}

/// Middleware for `/api/*`. The front service inserted [`ClientInfo`] and
/// [`ConnInfo`].
pub async fn require(State(gate): State<ApiGate>, mut request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    if !path.starts_with("/api/") {
        return next.run(request).await;
    }
    let Some(client) = request.extensions().get::<ClientInfo>().cloned() else {
        return missing_context();
    };
    let gate = match gate {
        ApiGate::Gate(gate) => gate,
        ApiGate::LoopbackOnly => {
            let loopback = request
                .extensions()
                .get::<ConnInfo>()
                .and_then(|conn| conn.peer)
                .is_some_and(|peer| is_loopback_address(&peer.to_string()));
            return if loopback {
                next.run(request).await
            } else {
                HttpError::new(
                    axum::http::StatusCode::UNAUTHORIZED,
                    "UNAUTHORIZED",
                    "Authentication required.",
                )
                .into_response()
            };
        }
    };
    let public = is_public(request.method().as_str(), &path);
    let admitted = gate
        .authenticate(
            GateRequest {
                method: request.method(),
                headers: request.headers(),
                client: &client,
                websocket: false,
                ticket: None,
            },
            public,
        )
        .await;
    match admitted {
        Ok(Admitted {
            principal,
            rotation,
        }) => {
            request.extensions_mut().insert(Caller(principal));
            let mut response = next.run(request).await;
            if let Some(rotation) = rotation {
                let value = match rotation.via {
                    Via::Cookie => cookies::http_date(rotation.expires_at).map(|expires| {
                        (
                            header::SET_COOKIE,
                            cookies::session(&rotation.credential, &expires, client.secure),
                        )
                    }),
                    Via::Bearer => Some((
                        header::HeaderName::from_static(ROTATION_HEADER),
                        rotation.credential,
                    )),
                };
                if let Some((name, value)) = value
                    && let Ok(value) = HeaderValue::from_str(&value)
                {
                    response.headers_mut().append(name, value);
                }
            }
            response
        }
        Err(refusal) => {
            let mode = if request.headers().contains_key(header::AUTHORIZATION) {
                "bearer"
            } else if request.headers().contains_key(header::COOKIE) {
                "cookie"
            } else {
                "none"
            };
            tracing::warn!(
                mode,
                "{} {} authorization failed",
                request.method(),
                super::path::loggable(&path)
            );
            refusal.into_response()
        }
    }
}

fn missing_context() -> Response {
    HttpError::new(
        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
        "INTERNAL_ERROR",
        "The request has no connection context.",
    )
    .into_response()
}
