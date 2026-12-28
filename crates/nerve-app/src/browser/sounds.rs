//! The notification tones in a browser: the same files as on the desktop,
//! decoded by Web Audio.

use wasm_bindgen::JsCast as _;
use wasm_bindgen_futures::{JsFuture, spawn_local};

use crate::browser::context::audio_context;

macro_rules! tones {
    ($($name:literal),*) => {
        /// Every tone of `notifications.events` but `none`.
        const TONES: &[(&str, &[u8])] = &[$((
            $name,
            include_bytes!(concat!("../../../../assets/sounds/", $name, ".mp3")),
        )),*];
    };
}

tones!(
    "alert", "bell", "chime", "click", "knock", "ping", "pop", "pulse", "ripple", "signal",
    "sparkle", "success"
);

/// Plays `name`; an unknown name (`none`) is silent.
pub fn play(name: &str) {
    let Some(&(name, bytes)) = TONES.iter().find(|(tone, _)| *tone == name) else {
        return;
    };
    let context = match audio_context() {
        Ok(context) => context,
        Err(e) => return tracing::warn!("notification sound: {e}"),
    };
    spawn_local(async move {
        let data = js_sys::Uint8Array::from(bytes).buffer();
        let decoded = match context.decode_audio_data(&data) {
            Ok(promise) => JsFuture::from(promise).await,
            Err(e) => Err(e),
        };
        let Some(buffer) = decoded
            .ok()
            .and_then(|b| b.dyn_into::<web_sys::AudioBuffer>().ok())
        else {
            return tracing::warn!("notification sound {name}: not decodable");
        };
        let Ok(node) = context.create_buffer_source() else {
            return;
        };
        node.set_buffer(Some(&buffer));
        if node.connect_with_audio_node(&context.destination()).is_ok() {
            let _ = node.start();
        }
    });
}
