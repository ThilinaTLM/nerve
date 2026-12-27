//! Persists a panel's [`SectionsLayout`] per panel and project in the
//! client's local storage, so each project keeps its own section sizes and
//! collapsed state (`panel-sections:<panel>:<project>`).

use gpui::App;
use nerve_ui::components::SectionsLayout;

use crate::local_storage::LocalStorage;

fn key(panel: &str, project: &str) -> String {
    format!("panel-sections:{panel}:{project}")
}

/// The stored layout, or the default (everything automatic) when none.
pub fn load(cx: &App, panel: &str, project: &str) -> SectionsLayout {
    LocalStorage::get(cx, &key(panel, project)).unwrap_or_default()
}

/// Stores the layout; local storage batches the disk write.
pub fn save(cx: &mut App, panel: &str, project: &str, layout: &SectionsLayout) {
    LocalStorage::set(cx, &key(panel, project), layout);
}
