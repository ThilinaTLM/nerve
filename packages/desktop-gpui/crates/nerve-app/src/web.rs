//! Running the app in a browser page that the daemon (or the dev proxy)
//! serves. GPUI adds the canvas to the page.

use gpui::{App, WindowOptions};
use nerve_client::DaemonTarget;
use nerve_ui::Assets;
use nerve_ui::platform::Platform;

use crate::local_storage::LocalStorage;
use crate::start;

/// Starts the app and returns; the browser's event loop runs it.
pub fn run() {
    gpui_platform::web_init();
    let agent = web_sys::window().and_then(|w| w.navigator().user_agent().ok());
    if agent.is_some_and(|agent| agent.contains("Mac OS")) {
        Platform::Mac.assume();
    }
    gpui_platform::single_threaded_web()
        .with_assets(Assets)
        .run(|cx: &mut App| {
            if let Err(e) = nerve_ui::load_fonts(cx) {
                log::error!("loading fonts: {e:#}");
            }
            LocalStorage::init_browser(cx);
            start::init(None, cx);
            let window = WindowOptions::default();
            start::open(DaemonTarget::SameOrigin, None, window, cx);
        });
}
