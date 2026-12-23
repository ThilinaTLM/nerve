//! Running the app in a browser page (`nerve-web`), which has signed in to a
//! Nerve server before it starts the app. GPUI adds the canvas to the page.

use std::rc::Rc;

use gpui::{App, WindowOptions};
use gpui_platform_web::{WebBackendPreference, WebPlatform};
use nerve_client::DaemonTarget;
use nerve_ui::Assets;
use nerve_ui::platform::Platform;

use crate::local_storage::LocalStorage;
use crate::start;

/// Starts the app and returns; the browser's event loop runs it. The page
/// decides between WebGPU (falling back to WebGL2 when it can't start) and
/// WebGL2 only, and signs in to the server at `origin`: see
/// `nerve-web/boot.js`.
pub fn run(origin: String, webgpu: bool) {
    gpui_platform::web_init();
    let agent = web_sys::window().and_then(|w| w.navigator().user_agent().ok());
    if agent.is_some_and(|agent| agent.contains("Mac OS")) {
        Platform::Mac.assume();
    }
    let backend = if webgpu {
        WebBackendPreference::Auto
    } else {
        WebBackendPreference::WebGl
    };
    // Single-threaded: threads need a nightly Rust and isolation headers.
    let platform = Rc::new(WebPlatform::new_with_backend(false, backend));
    gpui::Application::with_platform(platform)
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            if let Err(e) = nerve_ui::load_fonts(cx) {
                log::error!("loading fonts: {e:#}");
            }
            LocalStorage::init_browser(&origin, cx);
            start::init(None, cx);
            let window = WindowOptions::default();
            start::open(DaemonTarget::Server(origin.into()), None, window, cx);
        });
}

/// Leaves the app for the page's connection form.
pub fn change_server(cx: &mut App) {
    LocalStorage::flush_now(cx);
    if let Some(window) = web_sys::window() {
        let location = window.location();
        let _ = location.set_hash("connect");
        let _ = location.reload();
    }
}

/// Loads the page again, with the client the web server has now.
pub fn reload(cx: &mut App) {
    LocalStorage::flush_now(cx);
    if let Some(window) = web_sys::window() {
        let _ = window.location().reload();
    }
}
