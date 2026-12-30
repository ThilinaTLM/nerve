//! The desktop's HTTP: blocking `ureq` calls to the daemon on this machine,
//! made on a worker thread when awaited.

use std::io::Read as _;
use std::time::Duration;

use anyhow::{Context as _, Result};

use super::{Progress, Request, Response};
use crate::DaemonTarget;

/// Carries the credential's replacement (`CREDENTIAL_ROTATION_HEADER`).
const ROTATED: &str = "x-nerve-credential";

/// An agent for the daemon on this machine, never through a proxy.
pub(crate) fn agent(timeout: Duration) -> ureq::Agent {
    config(timeout).proxy(None).build().into()
}

/// An agent for `url`: through the system's proxy unless it is loopback, with
/// the system's certificates.
pub(crate) fn agent_for(url: &str, timeout: Duration) -> ureq::Agent {
    let proxy = crate::proxy::for_url(url).and_then(|proxy| {
        let mut builder = ureq::Proxy::builder(ureq::ProxyProtocol::Http)
            .host(&proxy.host)
            .port(proxy.port);
        if let Some((name, password)) = &proxy.user {
            builder = builder.username(name).password(password);
        }
        builder
            .build()
            .inspect_err(|e| tracing::warn!("unusable system proxy: {e}"))
            .ok()
    });
    config(timeout)
        .proxy(proxy)
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into()
}

pub(super) fn config(
    timeout: Duration,
) -> ureq::config::ConfigBuilder<ureq::typestate::AgentScope> {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
}

pub(crate) fn origin(target: &DaemonTarget) -> Result<String> {
    Ok(match target {
        DaemonTarget::Home(_) => {
            let port = target.read_daemon_file()?.port;
            format!("http://127.0.0.1:{port}")
        }
        DaemonTarget::Server(remote) => remote.origin().to_string(),
    })
}

pub(crate) fn url(target: &DaemonTarget, path: &str) -> Result<String> {
    let base = match target {
        DaemonTarget::Home(_) => origin(target)?,
        DaemonTarget::Server(remote) => remote.base().to_string(),
    };
    Ok(format!("{base}/api{path}"))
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

/// Where a request goes and the credential it carries.
pub(crate) struct Access {
    pub url: String,
    pub token: Option<String>,
    remote: Option<std::sync::Arc<crate::remote::RemoteServer>>,
}

impl Access {
    pub fn read(target: &DaemonTarget, path: &str) -> Result<Self> {
        let (token, remote) = match target {
            // A home the daemon cannot open may have no token. It then tells
            // this machine why through its lifecycle, without one.
            DaemonTarget::Home(_) => match target.read_token() {
                Err(_) if path == "/lifecycle" => (None, None),
                token => (Some(token?), None),
            },
            DaemonTarget::Server(remote) => (Some(remote.credential()), Some(remote.clone())),
        };
        let url = url(target, path)?;
        Ok(Self { url, token, remote })
    }

    pub fn agent(&self, timeout: Duration) -> ureq::Agent {
        match &self.remote {
            Some(remote) => match remote.link() {
                Some(link) => super::iroh::agent_over(link.clone(), timeout),
                None => agent_for(&self.url, timeout),
            },
            None => agent(timeout),
        }
    }

    /// Takes the replacement credential a reply may carry.
    pub fn accept(&self, headers: &ureq::http::HeaderMap) {
        if let Some(remote) = &self.remote
            && let Some(rotated) = headers.get(ROTATED).and_then(|v| v.to_str().ok())
        {
            remote.rotate(rotated);
        }
    }
}

fn call(access: Access, request: Request, mut progress: Option<Progress>) -> Result<Response> {
    let agent = access.agent(request.timeout);
    let mut call = ureq::http::Request::builder()
        .method(request.method.as_str())
        .uri(&access.url);
    if let Some(token) = &access.token {
        call = call.header("authorization", format!("Bearer {token}"));
    }
    for (name, value) in &request.headers {
        call = call.header(*name, value);
    }
    let reply = match request.body {
        Some(body) => agent.run(call.body(body)?),
        None => agent.run(call.body(())?),
    };
    let mut reply = reply.context(request.context)?;
    access.accept(reply.headers());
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
