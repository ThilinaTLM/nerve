//! What every request passes before a route: path normalisation, the Host
//! guard and CORS. The listener asks for the router per request, so the full
//! router can replace the boot router while connections stay open.

use std::convert::Infallible;
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, OnceLock};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures::FutureExt;
use serde_json::json;
use tower::ServiceExt;

use super::client::{self, ClientResolution, ConnInfo, header_value};
use super::error::{HttpError, json_response};
use super::host::HostAllowlist;
use super::{cors, path};

type Resolution = Box<dyn Fn() -> ClientResolution + Send + Sync>;

pub struct Front {
    allowlist: HostAllowlist,
    resolution: Resolution,
    boot: Router,
    full: OnceLock<Router>,
}

impl Front {
    pub fn new(
        allowlist: HostAllowlist,
        resolution: impl Fn() -> ClientResolution + Send + Sync + 'static,
        boot: Router,
    ) -> Arc<Self> {
        Arc::new(Front {
            allowlist,
            resolution: Box::new(resolution),
            boot,
            full: OnceLock::new(),
        })
    }

    /// Replaces the boot router, once.
    pub fn serve_full(&self, router: Router) {
        if self.full.set(router).is_err() {
            tracing::error!("the router was attached twice");
        }
    }

    pub async fn handle(
        &self,
        mut request: Request<Body>,
        conn: ConnInfo,
    ) -> Result<Response, Infallible> {
        let Some(uri) = path::normalize(request.uri()) else {
            return Ok((StatusCode::NOT_FOUND, "404 Not Found").into_response());
        };
        *request.uri_mut() = uri;
        let client = client::resolve(request.headers(), conn.clone(), &(self.resolution)());

        // The allowlist is against browsers, and none can speak iroh.
        if conn.iroh_key.is_none() && !self.allowlist.allows(&client.host, conn.via_tunnel) {
            return Ok(misdirected(request.headers().contains_key(header::UPGRADE)));
        }
        let path = request.uri().path().to_owned();
        let origin = cors::allowed_origin(&path, request.headers());
        if let Some(origin) = origin.clone()
            && let Some(mut response) = cors::preflight(request.method(), request.headers())
        {
            cors::decorate(&mut response, origin);
            return Ok(response);
        }

        let upgrade = header_value(request.headers(), header::UPGRADE.as_str()).is_some();
        request.extensions_mut().insert(conn);
        request.extensions_mut().insert(client);
        let router = self.full.get().unwrap_or(&self.boot).clone();
        let method = request.method().clone();
        let mut response = match AssertUnwindSafe(router.oneshot(request))
            .catch_unwind()
            .await
        {
            Ok(Ok(response)) => response,
            Ok(Err(never)) => match never {},
            Err(_) => {
                tracing::error!(%method, path = %path::loggable(&path), upgrade, "a request handler panicked");
                HttpError::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "INTERNAL_ERROR",
                    "The request failed unexpectedly.",
                )
                .into_response()
            }
        };
        if let Some(origin) = origin {
            cors::decorate(&mut response, origin);
        }
        Ok(response)
    }
}

fn misdirected(upgrade: bool) -> Response {
    if upgrade {
        return StatusCode::MISDIRECTED_REQUEST.into_response();
    }
    json_response(
        StatusCode::MISDIRECTED_REQUEST,
        &json!({ "error": { "code": "MISDIRECTED_REQUEST", "message": "Host header is not allowed." } }),
    )
}
