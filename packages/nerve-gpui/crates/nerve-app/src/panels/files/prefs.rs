//! The panel's preferences, kept in the client's local storage.

use serde::{Deserialize, Serialize};

use crate::local_storage::LocalStorage;

const KEY: &str = "files.preferences";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    pub hide_ignored: bool,
    pub show_dotfiles: bool,
    /// Reveal the active file in the tree (once files open in tabs).
    pub auto_reveal: bool,
    /// One row for a chain of folders that each hold only the next one.
    pub compact_folders: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            hide_ignored: false,
            show_dotfiles: true,
            auto_reveal: true,
            compact_folders: true,
        }
    }
}

impl Preferences {
    pub fn load(cx: &gpui::App) -> Self {
        LocalStorage::get(cx, KEY).unwrap_or_default()
    }

    pub fn save(&self, cx: &mut gpui::App) {
        LocalStorage::set(cx, KEY, self);
    }
}

#[cfg(test)]
#[path = "tests/prefs.rs"]
mod tests;
