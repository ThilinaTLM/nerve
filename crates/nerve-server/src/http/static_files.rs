//! The browser client served at `/`, and the built-in page without one.
//!
//! The build keeps everything but `index.html`, the manifest and the icons in a
//! directory named after its contents, so those files are cached for good. A
//! `.br` file is the Brotli form of the file without that suffix.

use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

/// Tells `boot.js` that a daemon served the page: its own origin is the server.
pub const DAEMON_MARKER: &str = "<meta name=\"nerve-server\" content=\"daemon\" />";

const CSP: &str = "default-src 'self'; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https:; font-src 'self' data:; media-src 'self' data: blob:; connect-src 'self' ws: wss:; worker-src 'self' blob:; manifest-src 'self'; object-src 'none'; base-uri 'self'; frame-ancestors 'none'";

pub struct StaticFiles {
    /// `None` when the package has no web client.
    root: Option<PathBuf>,
    /// Shown by the built-in page.
    address: String,
}

impl StaticFiles {
    pub fn new(root: Option<PathBuf>, address: String) -> Self {
        StaticFiles { root, address }
    }

    /// The reply to a `GET` of `path`, already normalised. `brotli` says whether
    /// the client accepts it.
    pub async fn serve(&self, path: &str, brotli: bool) -> Response {
        let requested = if path == "/" { "/index.html" } else { path };
        // The page is marked as it is served, so its plain form is used.
        let brotli = brotli && requested != "/index.html";
        if let Some(root) = &self.root {
            match find(root, requested, brotli).await {
                Found::File { body, brotli, name } => return file_response(&name, body, brotli),
                Found::Escape => return not_found(),
                Found::Missing => {}
            }
        }
        // Paths with a dot name files; everything else is a page of the app.
        if path.contains('.') && requested != "/index.html" {
            return not_found();
        }
        if let Some(root) = &self.root
            && let Found::File { body, brotli, .. } = find(root, "/index.html", false).await
        {
            return file_response("/index.html", body, brotli);
        }
        file_response("/index.html", self.fallback_page().into_bytes(), false)
    }

    fn fallback_page(&self) -> String {
        format!(
            "<!doctype html>\n<html lang=\"en\">\n  <head>\n    <meta charset=\"UTF-8\" />\n    \
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\" />\n    \
             <title>nerve</title>\n    <style>body {{ display: grid; place-items: center; min-height: 100vh; \
             margin: 0; font-family: system-ui, sans-serif; background: #2a241b; color: #ece1d7 }} \
             main {{ width: min(760px, calc(100vw - 3rem)) }}</style>\n  </head>\n  <body>\n    <main>\n      \
             <h1>nerve</h1>\n      <p>The daemon is running at <code>http://{}</code>.</p>\n      \
             <p>This server has no web app of its own. Connect to it with the Nerve desktop app, or from \
             the browser with the client that <code>npx @nervekit/web@latest</code> runs.</p>\n    \
             </main>\n  </body>\n</html>",
            self.address
        )
    }
}

enum Found {
    File {
        body: Vec<u8>,
        brotli: bool,
        name: String,
    },
    /// Outside the directory, by `..` or a symlink.
    Escape,
    Missing,
}

/// Only plain segments, so a path can never leave the directory.
fn is_plain(name: &str) -> bool {
    name.split('/')
        .all(|part| !part.is_empty() && part != "." && part != ".." && !part.contains(['\\', '\0']))
}

async fn find(root: &Path, path: &str, brotli: bool) -> Found {
    let Some(name) = path.strip_prefix('/').filter(|name| is_plain(name)) else {
        return Found::Missing;
    };
    let Ok(root) = tokio::fs::canonicalize(root)
        .await
        .map(nerve_compat::path::plain)
    else {
        return Found::Missing;
    };
    let mut candidates = vec![(root.join(name), false)];
    if brotli {
        candidates.insert(0, (root.join(format!("{name}.br")), true));
    }
    // A build that has only the compressed form still answers: every browser that
    // can run the client accepts Brotli.
    candidates.push((root.join(format!("{name}.br")), true));
    for (file, compressed) in candidates {
        let Ok(real) = tokio::fs::canonicalize(&file)
            .await
            .map(nerve_compat::path::plain)
        else {
            continue;
        };
        if !real.starts_with(&root) {
            return Found::Escape;
        }
        if let Ok(body) = tokio::fs::read(&real).await {
            return Found::File {
                body,
                brotli: compressed,
                name: path.to_owned(),
            };
        }
    }
    Found::Missing
}

fn content_type(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, extension)| extension) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("ico") => "image/x-icon",
        Some("txt") => "text/plain; charset=utf-8",
        Some("webmanifest") => "application/manifest+json",
        Some("woff2") => "font/woff2",
        Some("webp") => "image/webp",
        Some("ttf") => "font/ttf",
        _ => "application/octet-stream",
    }
}

fn cache_control(path: &str, content_type: &str) -> &'static str {
    let workbox = path
        .strip_prefix("/workbox-")
        .and_then(|rest| rest.strip_suffix(".js"))
        .is_some_and(|hash| !hash.is_empty() && !hash.contains('.'));
    if content_type.starts_with("text/html")
        || ["/sw.js", "/registerSW.js", "/service-worker.js"].contains(&path)
        || workbox
    {
        "no-cache"
    } else if path.starts_with("/assets/") || is_versioned(path) {
        "public, max-age=31536000, immutable"
    } else {
        "public, max-age=3600"
    }
}

/// In the build's content-hash directory: 16 hex digits.
fn is_versioned(path: &str) -> bool {
    path.split('/').nth(1).is_some_and(|directory| {
        directory.len() == 16 && directory.bytes().all(|b| b.is_ascii_hexdigit())
    }) && path.matches('/').count() > 1
}

fn file_response(path: &str, mut body: Vec<u8>, brotli: bool) -> Response {
    let content_type = content_type(path);
    if path == "/index.html" && !brotli {
        body = mark(body);
    }
    let mut response = Response::new(Body::from(body));
    let headers = response.headers_mut();
    let fixed = [
        (header::CONTENT_TYPE, content_type),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::CACHE_CONTROL, cache_control(path, content_type)),
        (header::CONTENT_SECURITY_POLICY, CSP),
    ];
    for (name, value) in fixed {
        headers.insert(name, HeaderValue::from_static(value));
    }
    if brotli {
        headers.insert(header::CONTENT_ENCODING, HeaderValue::from_static("br"));
    }
    response
}

/// Puts the marker first in `<head>`.
fn mark(body: Vec<u8>) -> Vec<u8> {
    let Ok(html) = std::str::from_utf8(&body) else {
        return body;
    };
    match html.split_once("<head>") {
        Some((before, after)) => format!("{before}<head>\n    {DAEMON_MARKER}{after}").into_bytes(),
        None => body,
    }
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, "Not found").into_response()
}

#[cfg(test)]
#[path = "tests/static_files.rs"]
mod tests;
