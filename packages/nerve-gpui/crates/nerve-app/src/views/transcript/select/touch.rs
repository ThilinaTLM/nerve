//! Selecting by finger. A long press opens the row's menu, whose Select text
//! selects the word that was pressed. While text is selected that way, a long
//! press selects another word instead, moving extends it word by word, and
//! lifting the finger opens the menu. A tap clears the selection.

use gpui::{Context, LongPressEvent, Pixels, Point, TouchPhase, Window};
use nerve_ui::selection::{Pointer, Selection, Unit};

use super::{PRESS_SLOP, TranscriptView};
use crate::transcript::rows::RowKey;

#[derive(Default)]
pub(super) struct Touch {
    /// The word under the last long press, until the menu it opened is done.
    word: Option<Selection<RowKey>>,
    /// The selection was made by finger, so long presses select.
    pub selecting: bool,
    /// The long press in progress selects.
    pressed: bool,
}

impl TranscriptView {
    fn word_at(&self, at: Point<Pixels>, cx: &gpui::App) -> Option<Selection<RowKey>> {
        let host = &self.select.host;
        let hit = host
            .near_text(at, PRESS_SLOP)
            .then(|| host.hit(at))
            .flatten()?;
        let word = host.unit(&hit, Unit::Word);
        if word.start == word.end {
            return None;
        }
        Some(Selection {
            anchor: self.anchor_at(word.start, cx)?,
            head: self.anchor_at(word.end, cx)?,
        })
    }

    /// Handles a long press before the rows do. Returns whether it is taken.
    pub(in crate::views::transcript) fn long_press(
        &mut self,
        event: &LongPressEvent,
        hovered: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let position = event.position;
        if event.phase == TouchPhase::Started {
            self.select.touch.pressed = false;
            self.select.touch.word = None;
            if !hovered {
                return false;
            }
            let word = self.word_at(position, cx);
            if !self.selecting_by_touch() || word.is_none() {
                self.select.touch.word = word;
                return false;
            }
            self.select.touch.pressed = true;
            self.pointer(
                Pointer::Down {
                    position,
                    clicks: 2,
                    shift: false,
                },
                cx,
            );
            return true;
        }
        if !self.select.touch.pressed {
            return false;
        }
        if event.phase == TouchPhase::Moved {
            self.pointer(
                Pointer::Move {
                    position,
                    pressed: true,
                },
                cx,
            );
            return true;
        }
        self.select.touch.pressed = false;
        self.pointer(Pointer::Up { position }, cx);
        if event.phase == TouchPhase::Ended
            && let Some(hit) = self.select.host.hit(position)
            && let Some(row) = self.row_at(hit.pos.row, cx)
        {
            self.open_menu(&row, position, window, cx);
        }
        true
    }

    pub(in crate::views::transcript) fn selecting_by_touch(&self) -> bool {
        self.select.touch.selecting && self.select.selection.is_some()
    }

    /// Whether the menu offers Select text: a finger opened it on a word.
    pub(in crate::views::transcript) fn can_select_text(&self) -> bool {
        self.select.touch.word.is_some()
    }

    /// Select text: selects the word that was pressed.
    pub(in crate::views::transcript) fn select_text(&mut self, cx: &mut Context<Self>) {
        if let Some(word) = self.select.touch.word.take() {
            self.select.selection = Some(word);
            self.select.touch.selecting = true;
            cx.notify();
        }
    }
}
