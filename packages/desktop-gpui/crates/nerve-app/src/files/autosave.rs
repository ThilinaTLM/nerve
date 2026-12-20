//! The auto save setting (`editor.autoSave` in `LocalStorage`): a client
//! setting, set from the editor's More menu.

use std::time::Duration;

use gpui::App;
use serde::{Deserialize, Serialize};

use crate::local_storage::LocalStorage;

const KEY: &str = "editor.autoSave";

/// How long typing must pause before [`AutoSaveMode::AfterDelay`] saves.
pub const DELAY: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AutoSaveMode {
    #[default]
    AfterDelay,
    OnFocusChange,
    Off,
}

impl AutoSaveMode {
    pub const ALL: [Self; 3] = [Self::AfterDelay, Self::OnFocusChange, Self::Off];

    pub fn label(self) -> &'static str {
        match self {
            Self::AfterDelay => "Auto save: after delay",
            Self::OnFocusChange => "Auto save: on focus change",
            Self::Off => "Auto save: off",
        }
    }

    pub fn load(cx: &App) -> Self {
        LocalStorage::get(cx, KEY).unwrap_or_default()
    }

    pub fn store(self, cx: &mut App) {
        LocalStorage::set(cx, KEY, &self);
    }
}
