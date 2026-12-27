//! The Nerve servers this browser or phone is paired with. The connection page
//! (`nerve-web/boot.js`, `android/connect.rs`) keeps them; a desktop client has
//! one and knows it by other means.

#[cfg(target_os = "android")]
use crate::android as host;
#[cfg(target_family = "wasm")]
use crate::web as host;

pub struct Server {
    pub origin: String,
    pub current: bool,
}

impl Server {
    /// The address without its scheme.
    pub fn name(&self) -> &str {
        self.origin
            .split_once("://")
            .map_or(&self.origin, |(_, host)| host)
    }
}

#[cfg(not(any(target_family = "wasm", target_os = "android")))]
pub fn known(_: &gpui::App) -> Vec<Server> {
    Vec::new()
}

#[cfg(any(target_family = "wasm", target_os = "android"))]
pub fn known(cx: &gpui::App) -> Vec<Server> {
    let (servers, last) = host::servers(cx);
    let is_last = |origin: &String| last.as_ref() == Some(origin);
    servers
        .into_iter()
        .map(|origin| Server {
            current: is_last(&origin),
            origin,
        })
        .collect()
}

/// Whether another server can be added: not to the page a daemon serves,
/// which may only talk to that daemon.
pub fn can_add() -> bool {
    #[cfg(target_family = "wasm")]
    return !host::served_by_daemon();
    #[cfg(not(target_family = "wasm"))]
    true
}

/// Loads the client again, connected to `origin`.
#[allow(unused_variables)]
pub fn switch(origin: &str, cx: &mut gpui::App) {
    #[cfg(any(target_family = "wasm", target_os = "android"))]
    host::switch_server(origin, cx);
}

/// Opens the connection page.
#[allow(unused_variables)]
pub fn add(cx: &mut gpui::App) {
    #[cfg(any(target_family = "wasm", target_os = "android"))]
    host::change_server(cx);
}

/// Drops the credential of the server in use, after signing out, and asks for
/// a server.
#[cfg(any(target_family = "wasm", target_os = "android"))]
pub fn forget_current(cx: &mut gpui::App) {
    host::forget_server(cx);
}
