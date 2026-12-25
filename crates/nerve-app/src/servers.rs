//! The Nerve servers this browser is paired with. The connection page
//! (`nerve-web/boot.js`) keeps them; a native client has one and knows it by
//! other means.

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

#[cfg(not(target_family = "wasm"))]
pub fn known() -> Vec<Server> {
    Vec::new()
}

#[cfg(target_family = "wasm")]
pub fn known() -> Vec<Server> {
    let (servers, last) = crate::web::servers();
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
    return !crate::web::served_by_daemon();
    #[cfg(not(target_family = "wasm"))]
    true
}

/// Loads the client again, connected to `origin`.
#[allow(unused_variables)]
pub fn switch(origin: &str, cx: &mut gpui::App) {
    #[cfg(target_family = "wasm")]
    crate::web::switch_server(origin, cx);
}

/// Opens the connection page.
#[allow(unused_variables)]
pub fn add(cx: &mut gpui::App) {
    #[cfg(target_family = "wasm")]
    crate::web::change_server(cx);
}
