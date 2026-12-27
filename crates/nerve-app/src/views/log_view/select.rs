//! Text selection in a log view (`row_select.rs`), anchored to line keys, so
//! it survives paging older output. Copy copies the selected lines.

use std::ops::Range;

use gpui::{App, ClipboardItem, Context, Keystroke, Window};
use nerve_ui::components::log_window::LogState;
use nerve_ui::selection::{Pointer, Pos};

use super::{LogView, Row, RowMap};
use crate::views::row_select::{KeyAction, SelectRows, assemble};

struct Lines<'a> {
    map: RowMap,
    state: &'a LogState,
}

impl SelectRows for Lines<'_> {
    type Key = String;

    fn key_at(&self, row: usize) -> Option<String> {
        let Row::Line(ix) = self.map.at(row) else {
            return None;
        };
        Some(self.state.line(ix)?.key.clone())
    }

    fn row_of(&self, key: &String) -> Option<usize> {
        (0..self.map.lines)
            .find(|&ix| self.state.line(ix).is_some_and(|line| &line.key == key))
            .map(|ix| self.map.line_start() + ix)
    }
}

impl LogView {
    /// The selected range in the current row order; `None` when empty.
    pub(super) fn selection_range(&self, cx: &App) -> Option<Range<Pos>> {
        self.select.range(&Lines {
            map: self.row_map(cx),
            state: self.logs.read(cx).state(),
        })
    }

    /// Handles the mouse as reported by the layer around the list. Returns
    /// whether the event is consumed.
    pub(super) fn pointer(&mut self, event: Pointer, cx: &mut Context<Self>) -> bool {
        let rows = Lines {
            map: self.row_map(cx),
            state: self.logs.read(cx).state(),
        };
        let outcome = self.select.pointer(event, &rows);
        if outcome.changed {
            cx.notify();
        }
        outcome.consumed
    }

    /// Per frame, see [`crate::views::row_select::RowSelect::frame`].
    pub(super) fn prepare_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rows = Lines {
            map: self.row_map(cx),
            state: self.logs.read(cx).state(),
        };
        if self.select.frame(&rows, &self.scroll, window) < 0. {
            self.pinned = false;
        }
    }

    /// The selected text, while the view has the focus.
    pub fn focused_selection(&self, window: &Window, cx: &App) -> Option<String> {
        (self.focus.contains_focused(window, cx))
            .then(|| self.selected_text(cx))
            .flatten()
    }

    /// The text of the selection, as Copy produces it.
    pub(super) fn selected_text(&self, cx: &App) -> Option<String> {
        let range = self.selection_range(cx)?;
        let map = self.row_map(cx);
        let logs = self.logs.read(cx);
        let state = logs.state();
        let mut rows: Vec<(usize, String)> = Vec::new();
        for rank in range.start.row..=range.end.row {
            if let Row::Line(ix) = map.at(rank)
                && let Some(line) = state.line(ix)
            {
                rows.push((rank, crate::views::transcript::visible_text(&line.text)));
            }
        }
        let lines: Vec<(usize, &str)> = rows
            .iter()
            .map(|(rank, text)| (*rank, text.as_str()))
            .collect();
        let text = assemble(&lines, &range);
        (!text.is_empty()).then_some(text)
    }

    /// The visible text of every loaded line, as Copy loaded output produces
    /// it.
    pub(super) fn loaded_text(&self, cx: &App) -> String {
        self.logs
            .read(cx)
            .state()
            .iter()
            .map(|line| crate::views::transcript::visible_text(&line.text))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Escape clears the selection; Copy copies it. Returns whether the key
    /// was used.
    pub(super) fn select_key(&mut self, keystroke: &Keystroke, cx: &mut Context<Self>) -> bool {
        match self.select.key(keystroke) {
            Some(KeyAction::Clear) => {
                self.select.clear();
                cx.notify();
                true
            }
            Some(KeyAction::Copy) => match self.selected_text(cx) {
                Some(text) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    true
                }
                None => false,
            },
            None => false,
        }
    }
}
