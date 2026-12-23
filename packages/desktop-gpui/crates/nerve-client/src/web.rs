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
