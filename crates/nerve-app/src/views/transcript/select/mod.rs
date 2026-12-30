//! Text selection in the transcript, across rows (the browser's selection on
//! the web). The selection is two anchors, (row key, text slot, source
//! offset), kept here and never tied to elements, so it survives scrolling,
//! the list recycling rows and streaming (which only appends). What is on
//! screen comes from `nerve_ui::selection`: every selectable text registers
//! itself while painting, and this controller resolves the mouse against it.
//! Tool cards and notices take part with the text they show (`slots.rs`,
//! `cards.rs`); their headers and buttons do not.
//!
//! Gestures: a press that moves a few pixels drags a selection, a double or
//! triple click selects a word or a block and a drag then extends by that
//! unit, a plain click or Escape clears, Shift+click extends. A drag near the
//! top or bottom edge scrolls the list. The controller never consumes a press,
//! so links, buttons and the row's context menu work as before; only the move
//! and release that end a drag are consumed (no click follows a selection).

mod cards;
pub(crate) mod copy;
pub(super) mod slots;
mod touch;

use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

use gpui::{App, ClipboardItem, Context, Keystroke, Pixels, Point, Window, px};
use nerve_ui::selection::{
    Anchor, Gesture, Host, Moved, Pointer, Pos, Selection, Unit, edge_scroll, extend_unit,
};

use super::TranscriptView;
use crate::transcript::rows::{Row, RowKey, RowKind};
use cards::Cards;
pub(super) use cards::is_card;
use copy::{Source, SourceKind};

/// How far above or below text a press still starts a selection.
const PRESS_SLOP: Pixels = px(8.);
/// Longest step the auto-scroll takes for one frame.
const MAX_SCROLL_STEP: Duration = Duration::from_millis(50);

pub struct SelectState {
    pub host: Rc<Host>,
    pub cards: Cards,
    selection: Option<Selection<RowKey>>,
    /// Where the press in progress started, until it becomes a drag.
    press: Option<Anchor<RowKey>>,
    /// The word or block a double or triple click selected, and what the drag
    /// extends by.
    origin: Option<Range<Pos>>,
    unit: Unit,
    gesture: Gesture,
    /// This drag changes the selection.
    dragging: bool,
    /// The press extended the selection (Shift+click): its release keeps it.
    extended: bool,
    touch: touch::Touch,
    mouse: Point<Pixels>,
    scrolled_at: Option<Instant>,
}

impl SelectState {
    pub fn new() -> Self {
        Self {
            host: Host::new(),
            cards: Cards::default(),
            selection: None,
            press: None,
            origin: None,
            unit: Unit::Char,
            gesture: Gesture::default(),
            dragging: false,
            extended: false,
            touch: touch::Touch::default(),
            mouse: Point::default(),
            scrolled_at: None,
        }
    }
}

impl TranscriptView {
    fn row_at(&self, rank: usize, cx: &App) -> Option<Rc<Row>> {
        self.folded
            .row(rank, self.transcript.read(cx).transcript().rows())
    }

    fn anchor_at(&self, pos: Pos, cx: &App) -> Option<Anchor<RowKey>> {
        Some(Anchor::new(self.row_at(pos.row, cx)?.key.clone(), pos))
    }

    /// The selected range in the current row order; `None` when empty.
    pub(super) fn selection_range(&self) -> Option<Range<Pos>> {
        let rank = |key: &RowKey| self.folded.index_of(key);
        self.select.selection.as_ref()?.range(&rank)
    }

    fn set_selection(&mut self, anchor: Pos, head: Pos, cx: &App) {
        let (Some(anchor), Some(head)) = (self.anchor_at(anchor, cx), self.anchor_at(head, cx))
        else {
            return;
        };
        self.select.selection = Some(Selection { anchor, head });
    }

    pub(super) fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.select.touch.selecting = false;
        if self.select.selection.take().is_some() {
            cx.notify();
        }
    }

    /// Moves the head to what is under the pointer, by the drag's unit.
    fn update_head(&mut self, cx: &App) {
        let Some(hit) = self.select.host.hit(self.select.mouse) else {
            return;
        };
        let Some(selection) = &self.select.selection else {
            return;
        };
        let rank = |key: &RowKey| self.folded.index_of(key);
        let Some(anchor) = selection.anchor.pos(&rank) else {
            return;
        };
        match (&self.select.origin, self.select.unit) {
            (Some(origin), unit) if unit != Unit::Char => {
                let unit = self.select.host.unit(&hit, unit);
                let (anchor, head) = extend_unit(origin, &unit);
                self.set_selection(anchor, head, cx);
            }
            _ => self.set_selection(anchor, hit.pos, cx),
        }
    }

    /// Handles the mouse as reported by the layer around the list. Returns
    /// whether the event is consumed.
    pub(super) fn pointer(&mut self, event: Pointer, cx: &mut Context<Self>) -> bool {
        match event {
            Pointer::Down {
                position,
                clicks,
                shift,
            } => {
                // The tap that closes the menu leaves the selection.
                if self.menu.is_open() && self.selecting_by_touch() {
                    return false;
                }
                self.select.mouse = position;
                self.select.gesture.press(position, clicks);
                self.select.press = None;
                self.select.dragging = false;
                self.select.extended = false;
                self.select.origin = None;
                self.select.unit = Unit::Char;
                let host = self.select.host.clone();
                let hit = host
                    .near_text(position, PRESS_SLOP)
                    .then(|| host.hit(position))
                    .flatten();
                let Some(hit) = hit else {
                    return false;
                };
                if clicks >= 2 {
                    let unit = if clicks == 2 { Unit::Word } else { Unit::Block };
                    let range = host.unit(&hit, unit);
                    if range.start != range.end {
                        self.select.unit = unit;
                        self.select.origin = Some(range.clone());
                        self.set_selection(range.start, range.end, cx);
                        cx.notify();
                    }
                } else if shift && let Some(selection) = &self.select.selection {
                    let rank = |key: &RowKey| self.folded.index_of(key);
                    if let Some(anchor) = selection.anchor.pos(&rank) {
                        self.set_selection(anchor, hit.pos, cx);
                        self.select.extended = true;
                        cx.notify();
                    }
                } else {
                    self.select.press = self.anchor_at(hit.pos, cx);
                }
                false
            }
            Pointer::Move { position, pressed } => {
                if !self.select.gesture.is_pressed() {
                    return false;
                }
                if !pressed {
                    // The release happened outside the window.
                    return self.pointer(Pointer::Up { position }, cx);
                }
                self.select.mouse = position;
                match self.select.gesture.moved(position) {
                    Moved::Ignored => false,
                    // The press was in a text field of a card.
                    Moved::Started if nerve_ui::text_area::is_selecting() => {
                        self.select.press = None;
                        self.select.origin = None;
                        false
                    }
                    Moved::Started => {
                        if self.select.gesture.clicks() < 2
                            && let Some(press) = self.select.press.take()
                        {
                            self.select.selection = Some(Selection {
                                anchor: press.clone(),
                                head: press,
                            });
                            self.select.dragging = true;
                        } else if self.select.origin.is_some() {
                            self.select.dragging = true;
                        }
                        self.drag_moved(cx)
                    }
                    Moved::Dragging => self.drag_moved(cx),
                }
            }
            Pointer::Up { .. } => {
                let Some(released) = self.select.gesture.release() else {
                    return false;
                };
                if std::mem::take(&mut self.select.dragging) {
                    cx.notify();
                    return true;
                }
                let extended = std::mem::take(&mut self.select.extended);
                if released.clicks == 1 && !released.dragged && !extended {
                    self.clear_selection(cx);
                }
                false
            }
        }
    }

    fn drag_moved(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.select.dragging {
            return false;
        }
        self.update_head(cx);
        cx.notify();
        true
    }

    /// Per frame: drops a selection whose rows are gone, scrolls while a drag
    /// sits near an edge, and hands the range to the painted texts.
    pub(super) fn prepare_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rank = |key: &RowKey| self.folded.index_of(key);
        if let Some(selection) = &self.select.selection
            && (selection.anchor.pos(&rank).is_none() || selection.head.pos(&rank).is_none())
        {
            self.select.selection = None;
            self.select.dragging = false;
        }
        if self.select.dragging {
            // The head follows the pointer over what the last frame painted.
            self.update_head(cx);
            let viewport = self.list_state.viewport_bounds();
            let speed = edge_scroll(self.select.mouse.y, viewport.top(), viewport.bottom());
            if speed == 0. {
                self.select.scrolled_at = None;
            } else {
                let now = Instant::now();
                let dt = self
                    .select
                    .scrolled_at
                    .replace(now)
                    .map_or(Duration::ZERO, |at| now.saturating_duration_since(at))
                    .min(MAX_SCROLL_STEP);
                if speed < 0. {
                    self.list_state.pause_following_tail();
                }
                self.list_state.scroll_by(px(speed * dt.as_secs_f32()));
                window.request_animation_frame();
            }
        } else {
            self.select.scrolled_at = None;
        }
        let range = self.selection_range();
        let folded = &self.folded;
        let selected = range.as_ref().map(|range| {
            let rows = range.start.row..=range.end.row;
            move |key: &RowKey| folded.index_of(key).is_some_and(|ix| rows.contains(&ix))
        });
        self.select.cards.end_frame(&self.select.host, selected);
        self.select.host.set_range(range);
    }

    /// The text of the selection, as Copy produces it.
    pub fn selected_text(&self, cx: &App) -> Option<String> {
        let range = self.selection_range()?;
        let mut sources = Vec::new();
        for rank in range.start.row..=range.end.row {
            if let Some(row) = self.row_at(rank, cx) {
                self.sources(rank, &row, &mut sources);
            }
        }
        let text = copy::assemble(&sources, &range);
        (!text.is_empty()).then_some(text)
    }

    /// The selectable texts of a row, in slot order.
    fn sources(&self, rank: usize, row: &Row, out: &mut Vec<Source>) {
        let source = |slot, text: &str, markdown| Source {
            row: rank,
            slot,
            text: text.to_string(),
            kind: if markdown {
                SourceKind::Markdown
            } else {
                SourceKind::Plain
            },
            tight: false,
        };
        match &row.kind {
            RowKind::User { text, .. } => out.push(source(0, text, false)),
            RowKind::Text { text, .. } => out.push(source(0, text, true)),
            RowKind::ThinkingGroup { parts, .. }
                if self.cache.get(&row.key).is_some_and(|s| s.message.shown) =>
            {
                out.extend(
                    parts
                        .iter()
                        .enumerate()
                        .map(|(ix, part)| source(ix as u32, part, true)),
                );
            }
            kind if is_card(kind) => {
                let select = &self.select;
                select
                    .cards
                    .sources(&select.host, rank, &row.key, kind, out);
            }
            _ => {}
        }
    }

    /// Escape clears the selection; Copy copies it. Returns whether the key
    /// was used.
    pub(super) fn select_key(&mut self, keystroke: &Keystroke, cx: &mut Context<Self>) -> bool {
        let m = &keystroke.modifiers;
        if self.select.selection.is_none() {
            return false;
        }
        if keystroke.key == "escape" && !m.modified() {
            self.clear_selection(cx);
            return true;
        }
        let copy = (m.platform || m.control) && !m.alt && !m.shift && keystroke.key == "c";
        if copy && let Some(text) = self.selected_text(cx) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            return true;
        }
        false
    }
}
