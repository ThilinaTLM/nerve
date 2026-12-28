//! The macOS menu bar. AppKit gets Hide, Minimize and the editing keys of the
//! system's own panels from it. A key bound in the app reaches the window
//! first, so a menu item's shortcut does not run its action a second time.

use gpui::{App, Menu, MenuItem, OsAction, SystemMenuType, Window};
use nerve_ui::platform::Platform;
use nerve_ui::text_area;

use crate::actions::{
    CloseWindow, HideApp, HideOtherApps, MinimizeWindow, OpenAbout, OpenSettings, Quit,
    ShowAllApps, ToggleFullScreen, ZoomWindow,
};
use crate::app_window;

/// Sets the menu bar, on macOS only. Call after the keys are bound, which
/// the menu shows.
pub(crate) fn install(cx: &mut App) {
    if !Platform::current().is_mac() {
        return;
    }
    cx.on_action(|_: &HideApp, cx| cx.hide());
    cx.on_action(|_: &HideOtherApps, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAllApps, cx| cx.unhide_other_apps());
    cx.on_action(|_: &MinimizeWindow, cx| on_window(cx, |window, _| window.minimize_window()));
    cx.on_action(|_: &ZoomWindow, cx| on_window(cx, |window, _| window.zoom_window()));
    cx.on_action(|_: &ToggleFullScreen, cx| on_window(cx, |window, _| window.toggle_fullscreen()));
    cx.on_action(|_: &CloseWindow, cx| {
        // Without a workspace (the start failed) nothing is worth keeping.
        if crate::shell::workspace::has_workspace(cx) {
            app_window::hide();
        } else {
            cx.quit();
        }
    });
    cx.set_menus(menus());
}

/// Deferred: an action runs while its window is being updated.
fn on_window(cx: &mut App, run: fn(&mut Window, &mut App)) {
    cx.defer(move |cx| {
        if let Some(window) = cx.windows().first().copied() {
            let _ = window.update(cx, |_, window, cx| run(window, cx));
        }
    });
}

fn menus() -> Vec<Menu> {
    vec![
        // macOS titles the first menu after the app.
        Menu::new("Nerve").items([
            MenuItem::action("About Nerve", OpenAbout),
            MenuItem::separator(),
            MenuItem::action("Settings", OpenSettings),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide Nerve", HideApp),
            MenuItem::action("Hide Others", HideOtherApps),
            MenuItem::action("Show All", ShowAllApps),
            MenuItem::separator(),
            MenuItem::action("Quit Nerve", Quit),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", text_area::Undo, OsAction::Undo),
            MenuItem::os_action("Redo", text_area::Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", text_area::Cut, OsAction::Cut),
            MenuItem::os_action("Copy", text_area::Copy, OsAction::Copy),
            MenuItem::os_action("Paste", text_area::Paste, OsAction::Paste),
            MenuItem::os_action("Select All", text_area::SelectAll, OsAction::SelectAll),
        ]),
        // AppKit adds its window list to a menu of this name.
        Menu::new("Window").items([
            MenuItem::action("Minimize", MinimizeWindow),
            MenuItem::action("Zoom", ZoomWindow),
            MenuItem::action("Toggle Full Screen", ToggleFullScreen),
            MenuItem::separator(),
            MenuItem::action("Close Window", CloseWindow),
        ]),
    ]
}
