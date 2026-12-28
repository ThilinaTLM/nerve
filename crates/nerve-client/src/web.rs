//! Helpers over the browser's API.

use anyhow::{Result, anyhow};
use wasm_bindgen::{JsCast as _, JsValue};

pub(crate) fn window() -> Result<web_sys::Window> {
    web_sys::window().ok_or_else(|| anyhow!("no browser window"))
}

/// The message of a thrown JavaScript value.
pub(crate) fn js_message(error: &JsValue) -> String {
    match error.dyn_ref::<js_sys::Error>() {
        Some(error) => String::from(error.message()),
        None => error.as_string().unwrap_or_else(|| format!("{error:?}")),
    }
}

/// Where the page keeps the device credential for a server; also written by
/// `nerve-web/boot.js` when it signs in.
fn credential_key(origin: &str) -> String {
    format!("nerve.credential {origin}")
}

fn storage() -> Option<web_sys::Storage> {
    window().ok()?.local_storage().ok().flatten()
}

/// Read for every request: another tab may have stored a rotated one.
pub(crate) fn credential(origin: &str) -> Option<String> {
    storage()?.get_item(&credential_key(origin)).ok()?
}

/// Stores the credential the daemon replaced the current one with.
pub(crate) fn store_credential(origin: &str, credential: &str) {
    let stored = storage().is_some_and(|s| s.set_item(&credential_key(origin), credential).is_ok());
    if !stored {
        tracing::warn!("the browser did not store the new sign-in; it ends within minutes");
    }
}
