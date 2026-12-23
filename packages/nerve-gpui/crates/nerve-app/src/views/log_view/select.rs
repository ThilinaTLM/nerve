//! Text selection in a log view, through `nerve_ui::selection`. The selection
//! is anchored to line keys, so it survives the list recycling rows and
//! paging older output; only the visible line texts register with the host.
//! Dragging near an edge scrolls the list; Copy copies the selected lines.

use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

use gpui::{App, ClipboardItem, Context, Keystroke, Pixels, Point, Window, point, px};
use nerve_ui::selection::{
    Anchor, Gesture, Host, Moved, Pointer, Pos, Selection, Unit, edge_scroll, extend_unit,
    local_range,
};

use super::{LogView, Row};

/// How far above or below text a press still starts a selection.
pub(super) const PRESS_SLOP: Pixels = px(8.);
/// Longest step the auto-scroll takes for one frame.
const MAX_SCROLL_STEP: Duration = Duration::from_millis(50);

pub struct SelectState {
    pub host: Rc<Host>,
    selection: Option<Selection<String>>,
    /// Where the press in progress started, until it becomes a drag.
    press: Option<Anchor<String>>,
    /// The word or line a double or triple click selected, and what the drag
    /// extends by.
    origin: Option<Range<Pos>>,
    unit: Unit,
    gesture: Gesture,
    /// This drag changes the selection.
    dragging: bool,
    /// The press extended the selection (Shift+click): its release keeps it.
    extended: bool,
    mouse: Point<Pixels>,
    scrolled_at: Option<Instant>,
}

impl SelectState {
    pub fn new() -> Self {
        Self {
            host: Host::new(),
            selection: None,
            press: None,
            origin: None,
            unit: Unit::Char,
            gesture: Gesture::default(),
            dragging: false,
            extended: false,
            mouse: Point::default(),
            scrolled_at: None,
        }
    }
}

impl LogView {
    fn row_key_at(&self, rank: usize, cx: &App) -> Option<String> {
        let map = self.row_map(cx);
        let Row::Line(ix) = map.at(rank) else {
            return None;
        };
        let logs = self.logs.read(cx);
        Some(logs.state().line(ix)?.key.clone())
    }

    fn rank_of_key(&self, key: &str, cx: &App) -> Option<usize> {
        let map = self.row_map(cx);
        let logs = self.logs.read(cx);
        let state = logs.state();
        (0..map.lines)
            .find(|&ix| state.line(ix).is_some_and(|line| line.key == key))
            .map(|ix| map.line_start() + ix)
    }

    fn anchor_at(&self, pos: Pos, cx: &App) -> Option<Anchor<String>> {
        Some(Anchor::new(self.row_key_at(pos.row, cx)?, pos))
    }

    /// The selected range in the current row order; `None` when empty.
    pub(super) fn selection_range(&self, cx: &App) -> Option<Range<Pos>> {
        let rank = |key: &String| self.rank_of_key(key, cx);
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
        let rank = |key: &String| self.rank_of_key(key, cx);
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
                    let rank = |key: &String| self.rank_of_key(key, cx);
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

    /// Per frame: drops a selection whose lines are gone, scrolls while a
    /// drag sits near an edge, and hands the range to the painted texts.
    pub(super) fn prepare_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rank = |key: &String| self.rank_of_key(key, cx);
        if let Some(selection) = &self.select.selection
            && (selection.anchor.pos(&rank).is_none() || selection.head.pos(&rank).is_none())
        {
            self.select.selection = None;
            self.select.dragging = false;
        }
        if self.select.dragging {
            self.update_head(cx);
            let handle = self.scroll.0.borrow().base_handle.clone();
            let bounds = handle.bounds();
            let speed = edge_scroll(self.select.mouse.y, bounds.top(), bounds.bottom());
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
                let offset = handle.offset();
                let max = handle.max_offset();
                let y = (offset.y - px(speed * dt.as_secs_f32())).clamp(-max.y, px(0.));
                handle.set_offset(point(offset.x, y));
                if speed < 0. {
                    self.pinned = false;
                }
                window.request_animation_frame();
            }
        } else {
            self.select.scrolled_at = None;
        }
        let range = self.selection_range(cx);
        self.select.host.set_range(range);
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

/// The text of `range` over rows `(row, line text)`, one line per row.
pub fn assemble(rows: &[(usize, &str)], range: &Range<Pos>) -> String {
    let mut out = Vec::new();
    for (row, text) in rows {
        let Some(local) = local_range(range, *row, 0) else {
            continue;
        };
        let mut end = local.end.min(text.len());
        let mut start = local.start.min(end);
        while !text.is_char_boundary(start) {
            start -= 1;
        }
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        out.push(&text[start..end]);
    }
    out.join("\n")
}

#[cfg(test)]
#[path = "tests/select.rs"]
mod tests;
