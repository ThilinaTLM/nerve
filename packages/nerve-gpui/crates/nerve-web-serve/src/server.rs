//! Answers the browser: the client's own files, and `/api` and `/ws` passed on
//! to the daemon.
//!
//! The daemon decides who may do what, so requests reach it as the browser
//! sent them: `Host`, `Origin`, cookies and forwarding headers unchanged.
//! Never add the daemon's local token here. The daemon sees every request
//! coming from this machine, so a token would make every visitor its owner.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::{Context as _, Result};
use bytes::Bytes;
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt as _, Full};
use hyper::body::Incoming;
use hyper::header::{self, HeaderValue};
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tokio::net::{TcpListener, TcpStream};

use crate::files::Files;

type Body = BoxBody<Bytes, hyper::Error>;

/// The page runs only its own scripts and talks only to this server.
const PAGE_POLICY: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; \
     style-src 'self' 'unsafe-inline'; img-src 'self' blob: data:; font-src 'self' data:; \
     connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Finds the daemon anew for each request: it may restart on another port.
pub type FindDaemon = Arc<dyn Fn() -> Result<SocketAddr> + Send + Sync>;

pub async fn serve(listener: TcpListener, files: Files, daemon: FindDaemon) -> Result<()> {
    let files = Arc::new(files);
    loop {
        let (stream, _) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(e) => {
                // For example, too many open files: wait for some to close.
                eprintln!("accepting a connection: {e}");
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                continue;
            }
        };
        let _ = stream.set_nodelay(true);
        let (files, daemon) = (files.clone(), daemon.clone());
        tokio::spawn(async move {
            let service = service_fn(move |request| {
                let (files, daemon) = (files.clone(), daemon.clone());
                async move { Ok::<_, Infallible>(answer(request, &files, &daemon).await) }
            });
            // An error here is a browser that went away.
            let _ = hyper::server::conn::http1::Builder::new()
                .serve_connection(TokioIo::new(stream), service)
                .with_upgrades()
                .await;
        });
    }
}

async fn answer(request: Request<Incoming>, files: &Files, daemon: &FindDaemon) -> Response<Body> {
    let path = request.uri().path();
    if path.starts_with("/api/") || path.starts_with("/ws/") {
        return forward(request, daemon).await.unwrap_or_else(|e| {
            let message = format!("The Nerve server can't be reached: {e:#}");
            let error = serde_json::json!({
                "error": { "code": "DAEMON_UNREACHABLE", "message": message }
            });
            respond(
                StatusCode::SERVICE_UNAVAILABLE,
                "application/json",
                Bytes::from(error.to_string()),
            )
        });
    }
    let head = request.method() == Method::HEAD;
    if !head && request.method() != Method::GET {
        return text(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed");
    }
    let Some(file) = files.get(path).await else {
        return text(StatusCode::NOT_FOUND, "Not found");
    };
    let length = file.body.len();
    let body = if head { Bytes::new() } else { file.body };
    let mut response = respond(StatusCode::OK, file.content_type, body);
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_LENGTH, length.into());
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(if file.immutable {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        }),
    );
    // Browsers accept Brotli on loopback and over HTTPS, the only ways here.
    if file.brotli {
        headers.insert(header::CONTENT_ENCODING, HeaderValue::from_static("br"));
    }
    response
}

/// Passes one request on, and its connection too when it becomes a WebSocket.
async fn forward(mut request: Request<Incoming>, daemon: &FindDaemon) -> Result<Response<Body>> {
    let stream = TcpStream::connect(daemon()?)
        .await
        .context("connecting to it")?;
    let _ = stream.set_nodelay(true);
    let (mut sender, connection) =
        hyper::client::conn::http1::handshake::<_, Incoming>(TokioIo::new(stream)).await?;
    tokio::spawn(connection.with_upgrades());

    let browser = request
        .headers()
        .contains_key(header::UPGRADE)
        .then(|| hyper::upgrade::on(&mut request));
    let mut response = sender.send_request(request).await?;
    if response.status() == StatusCode::SWITCHING_PROTOCOLS
        && let Some(browser) = browser
    {
        let upstream = hyper::upgrade::on(&mut response);
        tokio::spawn(async move {
            if let (Ok(browser), Ok(upstream)) = tokio::join!(browser, upstream) {
                let _ = tokio::io::copy_bidirectional(
                    &mut TokioIo::new(browser),
                    &mut TokioIo::new(upstream),
                )
                .await;
            }
        });
    }
    Ok(response.map(|body| body.boxed()))
}

fn text(status: StatusCode, message: &'static str) -> Response<Body> {
    respond(
        status,
        "text/plain; charset=utf-8",
        Bytes::from_static(message.as_bytes()),
    )
}

fn respond(status: StatusCode, content_type: &'static str, body: Bytes) -> Response<Body> {
    let mut response = Response::new(Full::new(body).map_err(|never| match never {}).boxed());
    *response.status_mut() = status;
    let headers = response.headers_mut();
    for (name, value) in [
        (header::CONTENT_TYPE, content_type),
        (header::CONTENT_SECURITY_POLICY, PAGE_POLICY),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

#[cfg(test)]
#[path = "tests/server.rs"]
mod tests;
