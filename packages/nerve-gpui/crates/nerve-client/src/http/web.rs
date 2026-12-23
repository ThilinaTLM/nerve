//! The browser's HTTP: `fetch` to the page's own origin. The browser adds the
//! session cookie, so no token is involved.

use anyhow::{Result, anyhow};
use futures::channel::oneshot;
use wasm_bindgen::{JsCast as _, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};

use super::{Progress, Request, Response};
use crate::DaemonTarget;
use crate::web::{js_message, window};

pub(crate) fn origin(_target: &DaemonTarget) -> Result<String> {
    window()?
        .location()
        .origin()
        .map_err(|e| anyhow!(js_message(&e)))
}

/// Runs `fetch` as its own task and hands the reply over a channel: browser
/// futures are not `Send`, and callers may need one that is.
pub(super) async fn send(
    _target: &DaemonTarget,
    request: Request,
    progress: Option<Progress>,
) -> Result<Response> {
    let (reply, result) = oneshot::channel();
    spawn_local(async move {
        let context = request.context;
        let response = fetch(request, progress)
            .await
            .map_err(|e| anyhow!(js_message(&e)).context(context));
        let _ = reply.send(response);
    });
    result
        .await
        .map_err(|_| anyhow!("the request was dropped"))?
}

/// Reports progress once, when the whole body is there.
async fn fetch(request: Request, progress: Option<Progress>) -> Result<Response, JsValue> {
    let init = web_sys::RequestInit::new();
    init.set_method(request.method.as_str());
    init.set_signal(Some(&web_sys::AbortSignal::timeout_with_u32(
        request.timeout.as_millis().min(u32::MAX as u128) as u32,
    )));
    let headers = web_sys::Headers::new()?;
    for (name, value) in &request.headers {
        headers.set(name, value)?;
    }
    init.set_headers(&headers);
    if let Some(body) = &request.body {
        init.set_body(&js_sys::Uint8Array::from(body.as_slice()));
    }
    let window = window().map_err(|e| JsValue::from_str(&e.to_string()))?;
    let url = format!("/api{}", request.path);
    let reply: web_sys::Response = JsFuture::from(window.fetch_with_str_and_init(&url, &init))
        .await?
        .dyn_into()?;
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
