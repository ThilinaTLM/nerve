//! What every entry point does after GPUI starts: theme, key bindings and the
//! workspace window.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use futures::StreamExt as _;
use futures::channel::mpsc;
use gpui::prelude::*;
use gpui::{App, Context, Entity, Window, WindowOptions};
use nerve_client::DaemonTarget;
use nerve_ui::{Theme, ThemeId};

use crate::connection::OwnedDaemon;
use crate::hub::Hub;
use crate::local_storage::LocalStorage;
use crate::shell::workspace::Workspace;
use crate::{actions, panels};

/// The theme's key in [`LocalStorage`].
pub const THEME_KEY: &str = "theme";

/// Needs the fonts and [`LocalStorage`]. `theme` becomes the stored theme.
pub fn init(theme: Option<ThemeId>, cx: &mut App) {
    load_theme(theme, cx);
    bind_keys(cx);
}

/// Shows `theme` and stores it, or shows the stored one.
pub fn load_theme(theme: Option<ThemeId>, cx: &mut App) {
    let theme = match theme {
        Some(theme) => {
            LocalStorage::set(cx, THEME_KEY, theme.key());
            theme
        }
        None => LocalStorage::get::<String>(cx, THEME_KEY)
            .and_then(|key| ThemeId::from_key(&key))
            .unwrap_or(ThemeId::NerveDark),
    };
    cx.set_global(Theme::new(theme));
}

fn bind_keys(cx: &mut App) {
    nerve_ui::text_area::bind_keys(cx);
    nerve_ui::prelude::bind_modal_keys(cx);
    nerve_ui::components::tree::bind_keys(cx);
    nerve_ui::code_editor::bind_keys(cx);
    crate::pdf::bind_keys(cx);
    panels::files::bind_keys(cx);
    panels::git::bind_keys(cx);
    panels::launches::bind_keys(cx);
    actions::bind_keys(cx);
}

/// The view of a window that uses `target`.
pub fn workspace(
    target: DaemonTarget,
    daemon: Option<OwnedDaemon>,
    links: mpsc::UnboundedReceiver<String>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Workspace {
    let started = web_time::Instant::now();
    let hub = cx.new(|cx| Hub::new(target, daemon, cx));
    // One record of how long the start took, for the desktop log.
    let mut reported = false;
    let connection = hub.read(cx).connection.clone();
    cx.observe(&connection, move |_, connection, cx| {
        if !reported && connection.read(cx).is_connected() {
            reported = true;
            let ms = started.elapsed().as_millis();
            log::info!(target: "nerve::startup", "Desktop startup ready in {ms} ms");
        }
    })
    .detach();
    follow_links(hub.clone(), links, cx);
    Workspace::new(hub, window, cx)
}

pub fn open(
    target: DaemonTarget,
    daemon: Option<OwnedDaemon>,
    requests: mpsc::UnboundedReceiver<Vec<PathBuf>>,
    links: mpsc::UnboundedReceiver<String>,
    window: WindowOptions,
    cx: &mut App,
) {
    let opened = cx.open_window(window, move |window, cx| {
        cx.new(|cx| workspace(target, daemon, links, window, cx))
    });
    let mut requests = requests;
    cx.spawn(async move |cx| {
        let window = match opened.await {
            Ok(window) => window,
            Err(e) => return log::error!("opening the window: {e:#}"),
        };
        while let Some(paths) = requests.next().await {
            let _ = window.update(cx, |workspace, window, cx| {
                cx.activate(true);
                window.activate_window();
                workspace.open_requested(paths, window, cx);
            });
        }
    })
    .detach();
}

/// Opens the conversations that links name, each once the daemon has listed
/// it; only the latest one waits.
fn follow_links(hub: Entity<Hub>, mut links: mpsc::UnboundedReceiver<String>, cx: &mut App) {
    let wanted = Rc::new(RefCell::new(None::<String>));
    let open = {
        let wanted = wanted.clone();
        move |hub: &Entity<Hub>, cx: &mut App| {
            let listed = wanted
                .borrow()
                .as_ref()
                .is_some_and(|id| hub.read(cx).summary(id, cx).is_some());
            if listed && let Some(id) = wanted.take() {
                hub.update(cx, |hub, cx| hub.open_agent(id, cx));
            }
        }
    };
    let index = hub.read(cx).index.clone();
    let (listed_hub, listed) = (hub.clone(), open.clone());
    cx.observe(&index, move |_, cx| listed(&listed_hub, cx))
        .detach();
    cx.spawn(async move |cx| {
        while let Some(id) = links.next().await {
            cx.update(|cx| {
                wanted.replace(Some(id));
                open(&hub, cx);
            });
        }
    })
    .detach();
}
