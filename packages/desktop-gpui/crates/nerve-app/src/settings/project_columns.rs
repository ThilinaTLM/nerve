//! Which User-only pages (General, Tools) show the project's column (the
//! web's `state/project-columns.ts`). Remembered per page, not per project,
//! in local storage under the web's key.

use gpui::App;
use serde_json::{Value, json};

use crate::local_storage::LocalStorage;

const STORAGE_KEY: &str = "nerve:settings-project-columns:v1";

/// A page that is User-only until the header switch adds the project's column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnPage {
    General,
    /// Its page arrives with milestone 2.
    #[cfg_attr(not(test), expect(dead_code))]
    Tools,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProjectColumns {
    pub general: bool,
    pub tools: bool,
}

impl ProjectColumns {
    /// Validates field by field; missing or corrupt values stay off.
    pub fn parse(value: &Value) -> Self {
        Self {
            general: value["general"] == true,
            tools: value["tools"] == true,
        }
    }

    pub fn to_json(self) -> Value {
        json!({ "general": self.general, "tools": self.tools })
    }

    pub fn load(cx: &App) -> Self {
        LocalStorage::get::<Value>(cx, STORAGE_KEY)
            .map(|v| Self::parse(&v))
            .unwrap_or_default()
    }

    pub fn shown(self, page: ColumnPage) -> bool {
        match page {
            ColumnPage::General => self.general,
            ColumnPage::Tools => self.tools,
        }
    }
}

pub fn set_shown(page: ColumnPage, shown: bool, cx: &mut App) {
    let mut columns = ProjectColumns::load(cx);
    match page {
        ColumnPage::General => columns.general = shown,
        ColumnPage::Tools => columns.tools = shown,
    }
    LocalStorage::set(cx, STORAGE_KEY, &columns.to_json());
}

#[cfg(test)]
#[path = "tests/project_columns.rs"]
mod tests;
