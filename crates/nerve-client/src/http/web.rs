//! The browser's HTTP: `fetch` to the server the page signed in to, with the
//! page's own credential and never the browser's cookies.

use anyhow::{Result, anyhow};
use futures::channel::oneshot;
use wasm_bindgen::{JsCast as _, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};

use super::{Progress, Request, Response};
use crate::DaemonTarget;
use crate::web::{credential, js_message, store_credential, window};

/// Carries the credential's replacement (`CREDENTIAL_ROTATION_HEADER`).
const ROTATED: &str = "x-nerve-credential";

pub(crate) fn origin(target: &DaemonTarget) -> Result<String> {
    let DaemonTarget::Server(origin) = target;
    Ok(origin.to_string())
}

/// Runs `fetch` as its own task and hands the reply over a channel: browser
/// futures are not `Send`, and callers may need one that is.
pub(super) async fn send(
    target: &DaemonTarget,
    request: Request,
    progress: Option<Progress>,
) -> Result<Response> {
    let (reply, result) = oneshot::channel();
    let DaemonTarget::Server(origin) = target.clone();
    spawn_local(async move {
        let context = request.context;
        let response = fetch(&origin, request, progress)
            .await
            .map_err(|e| anyhow!(js_message(&e)).context(context));
        let _ = reply.send(response);
    });
    result
        .await
        .map_err(|_| anyhow!("the request was dropped"))?
}

/// Reports progress once, when the whole body is there.
async fn fetch(
    origin: &str,
    request: Request,
    progress: Option<Progress>,
) -> Result<Response, JsValue> {
    let init = web_sys::RequestInit::new();
    init.set_method(request.method.as_str());
    init.set_credentials(web_sys::RequestCredentials::Omit);
    init.set_signal(Some(&web_sys::AbortSignal::timeout_with_u32(
        request.timeout.as_millis().min(u32::MAX as u128) as u32,
    )));
    let headers = web_sys::Headers::new()?;
    for (name, value) in &request.headers {
        headers.set(name, value)?;
    }
    if let Some(credential) = credential(origin) {
        headers.set("authorization", &format!("Bearer {credential}"))?;
    }
    init.set_headers(&headers);
    if let Some(body) = &request.body {
        init.set_body(&js_sys::Uint8Array::from(body.as_slice()));
    }
    let window = window().map_err(|e| JsValue::from_str(&e.to_string()))?;
    let url = format!("{origin}/api{}", request.path);
    let reply: web_sys::Response = JsFuture::from(window.fetch_with_str_and_init(&url, &init))
        .await?
        .dyn_into()?;
    if let Some(rotated) = reply.headers().get(ROTATED)? {
        store_credential(origin, &rotated);
    }
    let mut headers = Vec::new();
    for entry in reply.headers().entries() {
        let entry: js_sys::Array = entry?.dyn_into()?;
        if let (Some(name), Some(value)) = (entry.get(0).as_string(), entry.get(1).as_string()) {
            headers.push((name, value));
        }
    }
    let body = js_sys::Uint8Array::new(&JsFuture::from(reply.array_buffer()?).await?).to_vec();
    if let Some(mut progress) = progress {
        progress(body.len() as u64, Some(body.len() as u64));
    }
    Ok(Response {
        status: reply.status(),
        headers,
        body,
    })
}
