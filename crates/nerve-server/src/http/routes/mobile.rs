//! `/mobile-setup` and the CA download: all that the port for the same network answers
//! over plain HTTP, so that a phone can trust the certificate. Nothing on them is
//! secret: a pairing code stays in the fragment.

use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use crate::http::host::normalize_hostname;
use crate::network::Network;

const PAGE: &str = include_str!("mobile/setup.html");
const STYLES: &str = include_str!("mobile/styles.css");

/// What the pages say while HTTPS for the same network listens.
#[derive(Debug)]
pub struct MobileHttps {
    /// Of HTTPS and of these pages.
    pub port: u16,
    pub primary_host: String,
    pub hosts: Vec<String>,
    pub ca_cert_pem: String,
}

impl MobileHttps {
    pub fn app_url(&self, host: &str) -> String {
        format!("https://{}:{}", bracketed(host), self.port)
    }

    pub fn ca_cert_url(&self, host: &str) -> String {
        format!(
            "http://{}:{}/nerve-local-ca.pem",
            bracketed(host),
            self.port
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

pub fn router(network: Arc<Network>) -> Router {
    Router::new()
        .route("/mobile-setup", get(setup))
        .route("/nerve-local-ca.pem", get(certificate))
        .fallback(|| async { not_found() })
        .with_state(network)
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, "Not found").into_response()
}

async fn setup(State(network): State<Arc<Network>>, headers: HeaderMap) -> Response {
    let Some(https) = network.lan_https() else {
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

async fn certificate(State(network): State<Arc<Network>>) -> Response {
    let Some(https) = network.lan_https() else {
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
