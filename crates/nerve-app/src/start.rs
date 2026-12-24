//! What every entry point does after GPUI starts: theme, key bindings and the
//! workspace window.

use gpui::prelude::*;
use gpui::{App, WindowOptions};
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

pub fn open(
    target: DaemonTarget,
    daemon: Option<OwnedDaemon>,
    window: WindowOptions,
    cx: &mut App,
) {
    cx.open_window(window, move |window, cx| {
        let hub = cx.new(|cx| Hub::new(target, daemon, cx));
        cx.new(|cx| Workspace::new(hub, window, cx))
    })
    .detach_and_log_err(cx);
}
