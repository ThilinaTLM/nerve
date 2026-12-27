//! The page's one audio context. `nerve-web/boot.js` makes it and unlocks it
//! on the first tap (`window.nerveAudio`), because a browser only lets sound
//! start from a gesture.

use wasm_bindgen::{JsCast as _, JsValue};

pub(crate) fn audio_context() -> Result<web_sys::AudioContext, String> {
    let window = web_sys::window().ok_or("No browser window.")?;
    let key = JsValue::from_str("nerveAudio");
    let existing = js_sys::Reflect::get(&window, &key).ok();
    let context = match existing.and_then(|v| v.dyn_into::<web_sys::AudioContext>().ok()) {
        Some(context) => context,
        None => {
            let context = web_sys::AudioContext::new()
                .map_err(|_| "This browser has no audio output.".to_string())?;
            let _ = js_sys::Reflect::set(&window, &key, &context);
            context
        }
    };
    // Suspended until a gesture; harmless when it is running.
    let _ = context.resume();
    Ok(context)
}
