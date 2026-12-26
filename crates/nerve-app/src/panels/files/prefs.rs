//! The panel's preferences, kept in the client's local storage.

use nerve_ui::components::{PickerItem, PickerSection};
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

    /// The options menu's rows; [`Self::toggled`] takes their ids.
    pub fn sections(&self) -> Vec<PickerSection> {
        let row = |id, label, on| PickerItem::new(id, label).checked(on);
        vec![
            PickerSection::new(
                Some("Files"),
                vec![
                    row("hide-ignored", "Hide ignored files", self.hide_ignored),
                    row("show-dotfiles", "Show dotfiles", self.show_dotfiles),
                ],
            ),
            PickerSection::new(
                Some("Tree"),
                vec![
                    row("auto-reveal", "Auto reveal active file", self.auto_reveal),
                    row("compact-folders", "Compact folders", self.compact_folders),
                ],
            ),
        ]
    }

    /// The preferences with the option `id` switched.
    pub fn toggled(mut self, id: &str) -> Self {
        match id {
            "hide-ignored" => self.hide_ignored = !self.hide_ignored,
            "show-dotfiles" => self.show_dotfiles = !self.show_dotfiles,
            "auto-reveal" => self.auto_reveal = !self.auto_reveal,
            "compact-folders" => self.compact_folders = !self.compact_folders,
            _ => {}
        }
        self
    }
}

#[cfg(test)]
#[path = "tests/prefs.rs"]
mod tests;
