//! Running the app in a browser page (`nerve-web`), which has signed in to a
//! Nerve server before it starts the app. GPUI adds the canvas to the page.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use futures::channel::mpsc::UnboundedSender;
use gpui::{App, WindowOptions};
use gpui_platform_web::{WebBackendPreference, WebPlatform};
use nerve_client::DaemonTarget;
use nerve_ui::Assets;
use nerve_ui::phone;
use nerve_ui::platform::Platform;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast as _, JsValue};

use crate::local_storage::LocalStorage;
use crate::shell::workspace;
use crate::start;

/// Starts the app and returns; the browser's event loop runs it. The page
/// decides between WebGPU (falling back to WebGL2 when it can't start) and
/// WebGL2 only, and signs in to the server at `origin`: see
/// `nerve-web/boot.js`. `from_daemon` says the daemon itself served the page,
/// and `link` is the conversation its address asked for.
pub fn run(origin: String, webgpu: bool, from_daemon: bool, link: Option<String>) {
    FROM_DAEMON.set(from_daemon);
    let (sender, links) = futures::channel::mpsc::unbounded();
    if let Some(id) = link {
        let _ = sender.unbounded_send(id);
    }
    LINKS.set(Some(sender));
    // Before `web_init`, whose own console logger then stays out.
    let _ = log::set_logger(&crate::client_log::Forward(Console));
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
            // A page takes no folders from the system.
            let requests = futures::channel::mpsc::unbounded().1;
            start::open(
                DaemonTarget::Server(origin.into()),
                None,
                requests,
                links,
                window,
                cx,
            );
            follow_history(cx);
        });
}

/// The browser's console.
struct Console;

impl log::Log for Console {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = JsValue::from(format!("{}: {}", record.target(), record.args()));
        match record.level() {
            log::Level::Error => web_sys::console::error_1(&line),
            log::Level::Warn => web_sys::console::warn_1(&line),
            log::Level::Info => web_sys::console::info_1(&line),
            _ => web_sys::console::debug_1(&line),
        }
    }

    fn flush(&self) {}
}

thread_local! {
    /// Set once the page is on its way out, see [`reload`].
    static LEAVING: Cell<bool> = const { Cell::new(false) };
    static FROM_DAEMON: Cell<bool> = const { Cell::new(false) };
    /// Where [`open_linked`] puts what it is asked for.
    static LINKS: RefCell<Option<UnboundedSender<String>>> = const { RefCell::new(None) };
}

/// Whether the daemon served this page: it then has one server, itself.
pub fn served_by_daemon() -> bool {
    FROM_DAEMON.get()
}

/// Opens a conversation that a tapped notification names, while the app runs.
pub fn open_linked(conversation_id: String) {
    LINKS.with_borrow(|links| {
        if let Some(links) = links {
            let _ = links.unbounded_send(conversation_id);
        }
    });
}

const SERVER_KEY: &str = "nerve.server";
const CREDENTIAL_PREFIX: &str = "nerve.credential ";

/// The servers this browser is paired with, sorted, and the one in use
/// (`nerve-web/boot.js` keeps both).
pub fn servers(_: &App) -> (Vec<String>, Option<String>) {
    let storage = web_sys::window().and_then(|w| w.local_storage().ok().flatten());
    let Some(storage) = storage else {
        return Default::default();
    };
    let keys = (0..storage.length().unwrap_or(0)).filter_map(|ix| storage.key(ix).ok().flatten());
    let mut servers: Vec<String> = keys
        .filter_map(|key| key.strip_prefix(CREDENTIAL_PREFIX).map(str::to_string))
        .collect();
    servers.sort();
    (servers, storage.get_item(SERVER_KEY).ok().flatten())
}

/// Drops the credential of the server in use, after signing out, and loads
/// the page again: it asks to pair.
pub fn forget_server(cx: &mut App) {
    let storage = web_sys::window().and_then(|w| w.local_storage().ok().flatten());
    if let (Some(storage), (_, Some(origin))) = (storage, servers(cx)) {
        let _ = storage.remove_item(&format!("{CREDENTIAL_PREFIX}{origin}"));
        let _ = storage.remove_item(SERVER_KEY);
    }
    reload(cx);
}

/// Loads the page again, connected to `origin`.
pub fn switch_server(origin: &str, cx: &mut App) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item(SERVER_KEY, origin);
    }
    reload(cx);
}

/// Makes the browser's Back close sheets and pages. Its history holds one
/// entry per page and sheet, each with its depth as its state.
fn follow_history(cx: &mut App) {
    let Some(history) = web_sys::window().and_then(|w| w.history().ok()) else {
        return;
    };
    let entry = |depth: usize| JsValue::from_f64(depth as f64);
    let _ = history.replace_state(&entry(0), "");
    // The depth the browser is at.
    let at = Rc::new(Cell::new(0));
    // Going back takes the browser a moment. An entry added meanwhile would be
    // the one it leaves, so what else changed waits until it is done.
    let going = Rc::new(Cell::new(false));
    let follow = {
        let (at, going) = (at.clone(), going.clone());
        Rc::new(move || {
            // The menu that asked for another page closes now. Going back for
            // it would undo that.
            if LEAVING.get() || going.get() {
                return;
            }
            let depth = phone::depth();
            if depth < at.get() {
                going.set(true);
                let _ = history.go_with_delta(depth as i32 - at.get() as i32);
                return;
            }
            for next in at.get() + 1..=depth {
                let _ = history.push_state(&entry(next), "");
            }
            at.set(depth);
        })
    };
    let watcher = follow.clone();
    phone::watch_depth(move || watcher());
    let app = cx.to_async();
    let on_back =
        Closure::<dyn FnMut(web_sys::PopStateEvent)>::new(move |event: web_sys::PopStateEvent| {
            let to = event.state().as_f64().unwrap_or(0.) as usize;
            at.set(to);
            if going.replace(false) {
                follow();
                return;
            }
            let depth = phone::depth();
            if to < depth {
                app.update(|cx| workspace::go_back(depth - to, cx));
            }
        });
    if let Some(window) = web_sys::window() {
        let _ =
            window.add_event_listener_with_callback("popstate", on_back.as_ref().unchecked_ref());
    }
    // It listens for as long as the page lives.
    on_back.forget();
}

/// Leaves the app for the page's list of servers. That is a history entry of
/// its own, so Back returns to the app. Its state tells `nerve-web/boot.js`
/// that the app opened it, which a link to `#connect` cannot claim.
pub fn change_server(cx: &mut App) {
    if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
        let _ = history.push_state_with_url(&"connect".into(), "", Some("#connect"));
    }
    reload(cx);
}

/// Loads the page again, with the client the web server has now.
pub fn reload(cx: &mut App) {
    LocalStorage::flush_now(cx);
    LEAVING.set(true);
    if let Some(window) = web_sys::window() {
        let _ = window.location().reload();
    }
}
