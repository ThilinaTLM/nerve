//! Running the app on Android (`nerve-android`), as a client of a Nerve server
//! on another machine. The app has one window, whose root is either the
//! [`ConnectPage`] or the workspace of the server in use.

mod connect;
mod known_servers;
pub(crate) mod notifications;

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use futures::StreamExt as _;
use futures::channel::{mpsc, oneshot};
use gpui::{App, Global, Platform, Window, WindowOptions, prelude::*};
use nerve_client::{CredentialStore, DaemonTarget};
use nerve_ui::{Assets, Theme, phone};

use self::connect::ConnectPage;
use self::known_servers::KnownServers;
pub use self::notifications::Notifications;
use self::notifications::Taps;
use crate::local_storage::LocalStorage;
use crate::shell::workspace;
use crate::{files, start};

/// How scanning a QR code ended.
pub enum Scan {
    Code(String),
    Cancelled,
    /// The user does not let Nerve use the camera.
    NoCamera,
}

/// Opens the camera to scan a QR code.
pub type Scanner = Box<dyn Fn() -> oneshot::Receiver<Scan>>;

/// Answers whether Nerve may use the microphone, asking the user if needed.
pub type MicrophonePermission = Box<dyn Fn() -> oneshot::Receiver<bool>>;

pub struct Options {
    pub platform: Rc<dyn Platform>,
    /// The app's private folder.
    pub data: PathBuf,
    /// What the server lists this phone as.
    pub device_name: String,
    pub credentials: Arc<dyn CredentialStore>,
    /// Opens the on-screen keyboard.
    pub open_keyboard: Box<dyn Fn()>,
    pub scan: Scanner,
    pub ask_for_microphone: MicrophonePermission,
    pub notifications: Box<dyn Notifications>,
    /// The tags of the notifications the user taps.
    pub taps: mpsc::UnboundedReceiver<String>,
    /// Puts the app in the background.
    pub leave: Box<dyn Fn()>,
    /// Told whether the theme is dark, for the icons of the system's bars.
    pub dark: Box<dyn Fn(bool)>,
    /// Ends the process and starts the app again.
    pub restart: Box<dyn Fn()>,
    /// Opens a web page in the browser. GPUI's `open_url` does nothing here.
    pub open_url: Box<dyn Fn(&str)>,
}

/// What outlives the server in use.
struct Host {
    data: PathBuf,
    device_name: String,
    credentials: Arc<dyn CredentialStore>,
    servers: KnownServers,
    restart: Box<dyn Fn()>,
    scan: Scanner,
    ask_for_microphone: MicrophonePermission,
    notifications: Box<dyn Notifications>,
    taps: Taps,
    open_url: Box<dyn Fn(&str)>,
}

impl Global for Host {}

/// Runs the app until Android ends it.
pub fn run(options: Options) {
    files::local::set_daemon_remote();
    let Options {
        platform,
        data,
        device_name,
        credentials,
        open_keyboard,
        scan,
        ask_for_microphone,
        notifications,
        mut taps,
        leave,
        dark,
        restart,
        open_url,
    } = options;
    gpui::Application::with_platform(platform)
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            if let Err(e) = nerve_ui::load_fonts(cx) {
                tracing::error!("loading fonts: {e:#}");
            }
            LocalStorage::init_remote(&data, cx);
            start::init(None, cx);
            dark(cx.global::<Theme>().id.is_dark());
            cx.observe_global::<Theme>(move |cx| dark(cx.global::<Theme>().id.is_dark()))
                .detach();
            let servers = KnownServers::load(data.join("servers.json"));
            let last = servers.last().map(str::to_string);
            cx.set_global(Host {
                data,
                device_name,
                credentials,
                servers,
                restart,
                scan,
                ask_for_microphone,
                notifications,
                taps: Taps::new(),
                open_url,
            });
            phone::set_keyboard_opener(open_keyboard);
            // GPUI gets Back as Escape. Taken before the key bindings, of which
            // some page's would use it up. On the first page it leaves the app,
            // as Home does: GPUI cannot start twice in one process.
            cx.intercept_keystrokes(move |event, window, cx| {
                if event.keystroke.key != "escape" {
                    return;
                }
                cx.stop_propagation();
                if phone::keyboard_open(window) {
                    // This press closes the keyboard, which Android does.
                } else if phone::depth() > 0 {
                    // Not from within this window's own update.
                    cx.defer(|cx| workspace::go_back(1, cx));
                } else {
                    leave();
                }
            })
            .detach();
            cx.spawn(async move |cx| {
                while let Some(tag) = taps.next().await {
                    cx.update(|cx| cx.global_mut::<Host>().taps.tapped(tag));
                }
            })
            .detach();
            let opened = cx.open_window(WindowOptions::default(), move |window, cx| {
                cx.new(|cx| ConnectPage::new(last, window, cx))
            });
            cx.spawn(async move |_| {
                if let Err(e) = opened.await {
                    tracing::error!("opening the window: {e:#}");
                }
            })
            .detach();
        });
}

/// Keeps the server at `origin`, which accepted this phone, and connects to it
/// when the app starts again.
fn remember(origin: &str, cx: &mut App) {
    let host = cx.global_mut::<Host>();
    host.servers.add(origin);
    host.servers.set_last(Some(origin));
}

/// Shows the workspace of the server at `origin`, which accepted this phone.
fn show_workspace(origin: String, target: DaemonTarget, window: &mut Window, cx: &mut App) {
    remember(&origin, cx);
    let host = cx.global_mut::<Host>();
    let name: String = origin
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let storage = host.data.join("servers").join(name);
    LocalStorage::flush_now(cx);
    LocalStorage::init_remote(&storage, cx);
    start::load_theme(None, cx);
    let host = cx.global_mut::<Host>();
    // Now that there is something to be notified about.
    host.notifications.ask();
    let links = host.taps.links_out.take();
    let links = links.unwrap_or_else(|| mpsc::unbounded().1);
    window.replace_root(cx, |window, cx| {
        start::workspace(target, None, links, window, cx)
    });
}

/// Starts the app again, connecting to `origin` or asking for a server. A new
/// process, as the browser client loads its page again: what the workspace
/// started (connections, tasks) would outlive its view.
fn restart(origin: Option<&str>, cx: &mut App) {
    LocalStorage::flush_now(cx);
    let host = cx.global_mut::<Host>();
    host.servers.set_last(origin);
    (host.restart)();
}

/// Every server this phone is paired with, sorted, and the one in use.
pub fn servers(cx: &App) -> (Vec<String>, Option<String>) {
    let servers = &cx.global::<Host>().servers;
    (servers.all().to_vec(), servers.last().map(str::to_string))
}

pub fn notifications_allowed(cx: &App) -> bool {
    cx.global::<Host>().notifications.allowed()
}

/// Whether the user lets Nerve use the microphone; asks them if needed.
pub fn ask_for_microphone(cx: &App) -> oneshot::Receiver<bool> {
    (cx.global::<Host>().ask_for_microphone)()
}

/// Asks for the permission, or opens Android's settings.
pub fn manage_notifications(cx: &App) {
    cx.global::<Host>().notifications.manage();
}

pub fn switch_server(origin: &str, cx: &mut App) {
    restart(Some(origin), cx);
}

pub fn change_server(cx: &mut App) {
    restart(None, cx);
}

/// Drops the credential of the server in use, after signing out.
pub fn forget_server(cx: &mut App) {
    let host = cx.global_mut::<Host>();
    if let Some(origin) = host.servers.last().map(str::to_string) {
        host.credentials.forget(&origin);
        host.servers.forget(&origin);
    }
    restart(None, cx);
}
