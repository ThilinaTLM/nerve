//! `/mobile-setup` and the CA download, over plain HTTP so a phone can trust the
//! certificate. Nothing on them is secret: a pairing code stays in the fragment.

use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use crate::http::host::normalize_hostname;

const PAGE: &str = include_str!("mobile/setup.html");
const STYLES: &str = include_str!("mobile/styles.css");

/// What the pages say while mobile HTTPS listens.
#[derive(Debug)]
pub struct MobileHttps {
    pub http_port: u16,
    pub https_port: u16,
    pub primary_host: String,
    pub hosts: Vec<String>,
    pub ca_cert_pem: String,
}

impl MobileHttps {
    pub fn app_url(&self, host: &str) -> String {
        format!("https://{}:{}", bracketed(host), self.https_port)
    }

    pub fn ca_cert_url(&self, host: &str) -> String {
        format!(
            "http://{}:{}/nerve-local-ca.pem",
            bracketed(host),
            self.http_port
        )
    }
}

fn bracketed(host: &str) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_owned()
    }
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `None` answers 404, so the app's `index.html` is not served instead.
pub fn router(https: Option<Arc<MobileHttps>>) -> Router {
    Router::new()
        .route("/mobile-setup", get(setup))
        .route("/nerve-local-ca.pem", get(certificate))
        .with_state(https)
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, "Not found").into_response()
}

async fn setup(State(https): State<Option<Arc<MobileHttps>>>, headers: HeaderMap) -> Response {
    let Some(https) = https else {
        return not_found();
    };
    // Stay on the network the visitor came through when the certificate covers it.
    let requested = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .map(normalize_hostname)
        .filter(|host| https.hosts.contains(host));
    let host = requested.as_deref().unwrap_or(&https.primary_host);
    let page = PAGE
        .replace("{styles}", &format!("\n{STYLES}    "))
        .replace("{ca}", &escape(&https.ca_cert_url(host)))
        .replace("{secure}", &escape(&format!("{}/", https.app_url(host))));
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::REFERRER_POLICY, "no-referrer"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        page,
    )
        .into_response()
}

async fn certificate(State(https): State<Option<Arc<MobileHttps>>>) -> Response {
    let Some(https) = https else {
        return not_found();
    };
    (
        [
            (header::REFERRER_POLICY, "no-referrer"),
            (
                header::CONTENT_TYPE,
                "application/x-pem-file; charset=utf-8",
            ),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"nerve-local-ca.pem\"",
            ),
        ],
        https.ca_cert_pem.clone(),
    )
        .into_response()
}
