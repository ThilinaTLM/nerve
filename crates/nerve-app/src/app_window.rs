//! The window on macOS, where closing it leaves Nerve running: the app is
//! hidden, so the server, its agents and the window's state stay as they are.
//! The Dock icon, a later launch and a notification show it again.

use gpui::{App, Window};
use nerve_ui::platform::Platform;

/// Whether closing the window leaves the app running.
pub(crate) fn stays_running() -> bool {
    cfg!(not(any(target_family = "wasm", target_os = "android"))) && Platform::current().is_mac()
}

/// Hides the app, window and all. Nothing to do off macOS.
pub(crate) fn hide() {
    #[cfg(target_os = "macos")]
    if let Some(thread) = objc2_foundation::MainThreadMarker::new() {
        objc2_app_kit::NSApplication::sharedApplication(thread).hide(None);
    }
}

/// Brings the window to the front, also when the app is hidden.
pub(crate) fn present(window: &mut Window, cx: &mut App) {
    #[cfg(target_os = "macos")]
    if let Some(thread) = objc2_foundation::MainThreadMarker::new() {
        objc2_app_kit::NSApplication::sharedApplication(thread).unhide(None);
    }
    cx.activate(true);
    window.activate_window();
}

#[cfg(test)]
#[path = "tests/app_window.rs"]
mod tests;
