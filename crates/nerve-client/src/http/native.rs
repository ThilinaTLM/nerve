//! The desktop's HTTP: blocking `ureq` calls to the daemon on this machine,
//! made on a worker thread when awaited.

use std::io::Read as _;
use std::time::Duration;

use anyhow::{Context as _, Result};

use super::{Progress, Request, Response};
use crate::DaemonTarget;

pub(crate) fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .build()
        .into()
}

pub(crate) fn origin(target: &DaemonTarget) -> Result<String> {
    let port = target.read_daemon_file()?.port;
    Ok(format!("http://127.0.0.1:{port}"))
}

pub(crate) fn url(target: &DaemonTarget, path: &str) -> Result<String> {
    Ok(format!("{}/api{path}", origin(target)?))
}

/// Without a daemon this fails on the awaiting thread; only the network call
/// uses a worker. (GPUI's test scheduler panics when another thread wakes a
/// task, so tests without a daemon depend on this.) Dropping the future
/// abandons a request that already started; it does not stop it.
pub(super) async fn send(
    target: &DaemonTarget,
    request: Request,
    progress: Option<Progress>,
) -> Result<Response> {
    let access = Access::read(target, &request.path)?;
    blocking::unblock(move || call(access, request, progress)).await
}

/// The same request on the calling thread, for threads that block anyway.
pub(super) fn send_blocking(
    target: &DaemonTarget,
    request: Request,
    progress: Option<Progress>,
) -> Result<Response> {
    call(Access::read(target, &request.path)?, request, progress)
}

/// Where a request goes and the token it carries, from the daemon's home.
struct Access {
    url: String,
    token: Option<String>,
}

impl Access {
    fn read(target: &DaemonTarget, path: &str) -> Result<Self> {
        // A home the daemon cannot open may have no token. It then tells this
        // machine why through its lifecycle, without one.
        let token = match target.read_token() {
            Err(_) if path == "/lifecycle" => None,
            token => Some(token?),
        };
        let url = url(target, path)?;
        Ok(Self { url, token })
    }
}

fn call(access: Access, request: Request, mut progress: Option<Progress>) -> Result<Response> {
    let mut call = ureq::http::Request::builder()
        .method(request.method.as_str())
        .uri(access.url);
    if let Some(token) = access.token {
        call = call.header("authorization", format!("Bearer {token}"));
    }
    for (name, value) in &request.headers {
        call = call.header(*name, value);
    }
    let agent = agent(request.timeout);
    let reply = match request.body {
        Some(body) => agent.run(call.body(body)?),
        None => agent.run(call.body(())?),
    };
    let mut reply = reply.context(request.context)?;
    let mut response = Response {
        status: reply.status().as_u16(),
        headers: reply
            .headers()
            .iter()
            .filter_map(|(name, value)| {
                Some((name.as_str().to_string(), value.to_str().ok()?.to_string()))
            })
            .collect(),
        body: Vec::new(),
    };
    let expected = response.content_length();
    let mut body = Vec::with_capacity(expected.unwrap_or(0).min(256 << 20) as usize);
    let mut reader = reply.body_mut().as_reader();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut chunk).context("reading the reply")?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
        if let Some(progress) = &mut progress {
            progress(body.len() as u64, expected);
        }
    }
    response.body = body;
    Ok(response)
}
