//! Text selection in a log view (`row_select.rs`) over the command and the
//! lines, anchored to row keys, so it survives paging older output. Copy
//! copies the selected text, without the breaks that wrapping shows.

use std::ops::Range;

use gpui::{App, ClipboardItem, Context, Keystroke, Window};
use nerve_ui::selection::{Pointer, Pos};

use super::{LogView, Row, RowKey};
use crate::views::row_select::{KeyAction, SelectRows, assemble};

struct TextRows<'a>(&'a [RowKey]);

impl SelectRows for TextRows<'_> {
    type Key = RowKey;

    fn key_at(&self, row: usize) -> Option<RowKey> {
        (self.0.get(row))
            .filter(|key| matches!(key, RowKey::Command | RowKey::Line(_)))
            .cloned()
    }

    fn row_of(&self, key: &RowKey) -> Option<usize> {
        self.0.iter().position(|row| row == key)
    }
}

impl LogView {
    /// The selected range in the current row order; `None` when empty.
    pub(super) fn selection_range(&self) -> Option<Range<Pos>> {
        self.select.range(&TextRows(&self.rows))
    }

    /// The text of a row that can be selected, as it is shown.
    fn row_text(&self, row: usize, cx: &App) -> Option<String> {
        if row >= self.rows.len() {
            return None;
        }
        match self.row_map(cx).at(row) {
            Row::Command => Some(self.command_text().to_string()),
            Row::Line(ix) => {
                let line = self.logs.read(cx).state().line(ix)?;
                Some(crate::views::transcript::visible_text(&line.text))
            }
            _ => None,
        }
    }

    /// Selects the command and every loaded line.
    pub(super) fn select_all(&mut self, cx: &mut Context<Self>) {
        let rows = TextRows(&self.rows);
        let text_rows = || (0..self.rows.len()).filter(|&row| rows.key_at(row).is_some());
        let (Some(first), Some(last)) = (text_rows().next(), text_rows().next_back()) else {
            return;
        };
        let end = self.row_text(last, cx).map_or(0, |text| text.len());
        self.select
            .set(Pos::new(first, 0, 0), Pos::new(last, 0, end), &rows);
        cx.notify();
    }

    /// Handles the mouse as reported by the layer around the list. Returns
    /// whether the event is consumed.
    pub(super) fn pointer(&mut self, event: Pointer, cx: &mut Context<Self>) -> bool {
        let outcome = self.select.pointer(event, &TextRows(&self.rows));
        if outcome.changed {
            cx.notify();
        }
        outcome.consumed
    }

    /// Per frame, see [`crate::views::row_select::RowSelect::frame`].
    pub(super) fn prepare_selection(&mut self, window: &mut Window) {
        (self.select).frame(&TextRows(&self.rows), &self.scroll.within_reach(), window);
    }

    /// The selected text, while the view has the focus.
    pub fn focused_selection(&self, window: &Window, cx: &App) -> Option<String> {
        (self.focus.contains_focused(window, cx))
            .then(|| self.selected_text(cx))
            .flatten()
    }

    /// The text of the selection, as Copy produces it.
    pub(super) fn selected_text(&self, cx: &App) -> Option<String> {
        let range = self.selection_range()?;
        let rows: Vec<(usize, String)> = (range.start.row..=range.end.row)
            .filter_map(|row| Some((row, self.row_text(row, cx)?)))
            .collect();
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

    /// Escape clears the selection, Copy copies it and Select all selects
    /// everything. Returns whether the key was used.
    pub(super) fn select_key(&mut self, keystroke: &Keystroke, cx: &mut Context<Self>) -> bool {
        let m = &keystroke.modifiers;
        if m.secondary(cx) && m.number_of_modifiers() == 1 && keystroke.key == "a" {
            self.select_all(cx);
            return true;
        }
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
