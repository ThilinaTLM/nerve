//! Editor settings that outlive a tab (`editor.prefs` in `LocalStorage`):
//! soft wrap and the find panel's options. Auto save has its own key
//! (`editor.autoSave`, see [`super::autosave`]).

use gpui::App;
use nerve_ui::code_editor::SearchOptions;
use serde::{Deserialize, Serialize};

use crate::local_storage::LocalStorage;

const KEY: &str = "editor.prefs";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EditorPrefs {
    pub wrap_lines: bool,
    pub highlight_occurrences: bool,
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
}

impl EditorPrefs {
    pub fn load(cx: &App) -> Self {
        LocalStorage::get(cx, KEY).unwrap_or_default()
    }

    pub fn save(self, cx: &mut App) {
        LocalStorage::set(cx, KEY, &self);
    }

    pub fn search_options(&self) -> SearchOptions {
        SearchOptions {
            match_case: self.match_case,
            whole_word: self.whole_word,
            regex: self.regex,
        }
    }

    pub fn set_wrap_lines(cx: &mut App, wrap_lines: bool) {
        let mut prefs = Self::load(cx);
        if prefs.wrap_lines != wrap_lines {
            prefs.wrap_lines = wrap_lines;
            prefs.save(cx);
        }
    }

    pub fn set_highlight_occurrences(cx: &mut App, highlight: bool) {
        let mut prefs = Self::load(cx);
        if prefs.highlight_occurrences != highlight {
            prefs.highlight_occurrences = highlight;
            prefs.save(cx);
        }
    }

    pub fn set_search_options(cx: &mut App, options: SearchOptions) {
        let mut prefs = Self::load(cx);
        let search = prefs.search_options();
        if search != options {
            prefs.match_case = options.match_case;
            prefs.whole_word = options.whole_word;
            prefs.regex = options.regex;
            prefs.save(cx);
        }
    }
}

#[cfg(test)]
#[path = "tests/editor_prefs.rs"]
mod tests;
