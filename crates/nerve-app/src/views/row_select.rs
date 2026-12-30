//! Text selection across the rows of a list, through `nerve_ui::selection`.
//! The selection is anchored to row keys, so it survives the list recycling,
//! adding and removing rows; only the visible texts register with the host.
//! Dragging near an edge scrolls the list. The log view, the tool call page
//! and `page_select` use it.

use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

use gpui::{Keystroke, Pixels, Point, Window, point, px};
use nerve_ui::components::ScrollableHandle;
use nerve_ui::selection::{
    Anchor, Gesture, Host, Moved, Pointer, Pos, Selection, Unit, edge_scroll, extend_unit,
    local_range,
};

/// How far above or below text a press still starts a selection.
pub const PRESS_SLOP: Pixels = px(8.);
/// Longest step the auto-scroll takes for one frame.
const MAX_SCROLL_STEP: Duration = Duration::from_millis(50);

/// The rows a selection spans, in their current order.
pub trait SelectRows {
    type Key: Clone + PartialEq;

    /// The key of a row with text.
    fn key_at(&self, row: usize) -> Option<Self::Key>;
    fn row_of(&self, key: &Self::Key) -> Option<usize>;
}

/// What a mouse event did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// The event belongs to the selection.
    pub consumed: bool,
    /// The selection may look different: draw again.
    pub changed: bool,
}

/// What a key does to a selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    Clear,
    Copy,
}

pub struct RowSelect<K> {
    pub host: Rc<Host>,
    selection: Option<Selection<K>>,
    /// Where the press in progress started, until it becomes a drag.
    press: Option<Anchor<K>>,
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

impl<K: Clone + PartialEq> RowSelect<K> {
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

    /// The selected range in the current row order; `None` when empty.
    pub fn range(&self, rows: &impl SelectRows<Key = K>) -> Option<Range<Pos>> {
        self.selection.as_ref()?.range(&|key: &K| rows.row_of(key))
    }

    /// Drops the selection; `false` without one.
    pub fn clear(&mut self) -> bool {
        self.selection.take().is_some()
    }

    /// Selects from `anchor` to `head`.
    pub fn set(&mut self, anchor: Pos, head: Pos, rows: &impl SelectRows<Key = K>) {
        let at = |pos: Pos| Some(Anchor::new(rows.key_at(pos.row)?, pos));
        if let (Some(anchor), Some(head)) = (at(anchor), at(head)) {
            self.selection = Some(Selection { anchor, head });
        }
    }

    /// Moves the head to what is under the pointer, by the drag's unit.
    fn update_head(&mut self, rows: &impl SelectRows<Key = K>) {
        let Some(hit) = self.host.hit(self.mouse) else {
            return;
        };
        let Some(selection) = &self.selection else {
            return;
        };
        let Some(anchor) = selection.anchor.pos(&|key: &K| rows.row_of(key)) else {
            return;
        };
        match (&self.origin, self.unit) {
            (Some(origin), unit) if unit != Unit::Char => {
                let unit = self.host.unit(&hit, unit);
                let (anchor, head) = extend_unit(origin, &unit);
                self.set(anchor, head, rows);
            }
            _ => self.set(anchor, hit.pos, rows),
        }
    }

    /// Handles the mouse as reported by the layer around the list.
    pub fn pointer(&mut self, event: Pointer, rows: &impl SelectRows<Key = K>) -> Outcome {
        let mut outcome = Outcome::default();
        match event {
            Pointer::Down {
                position,
                clicks,
                shift,
            } => {
                self.mouse = position;
                self.gesture.press(position, clicks);
                self.press = None;
                self.dragging = false;
                self.extended = false;
                self.origin = None;
                self.unit = Unit::Char;
                let hit = self
                    .host
                    .near_text(position, PRESS_SLOP)
                    .then(|| self.host.hit(position))
                    .flatten();
                let Some(hit) = hit else {
                    return outcome;
                };
                if clicks >= 2 {
                    let unit = if clicks == 2 { Unit::Word } else { Unit::Block };
                    let range = self.host.unit(&hit, unit);
                    if range.start != range.end {
                        self.unit = unit;
                        self.origin = Some(range.clone());
                        self.set(range.start, range.end, rows);
                        outcome.changed = true;
                    }
                } else if shift && let Some(selection) = &self.selection {
                    if let Some(anchor) = selection.anchor.pos(&|key: &K| rows.row_of(key)) {
                        self.set(anchor, hit.pos, rows);
                        self.extended = true;
                        outcome.changed = true;
                    }
                } else {
                    self.press = rows
                        .key_at(hit.pos.row)
                        .map(|key| Anchor::new(key, hit.pos));
                }
            }
            Pointer::Move { position, pressed } => {
                if !self.gesture.is_pressed() {
                    return outcome;
                }
                if !pressed {
                    // The release happened outside the window.
                    return self.pointer(Pointer::Up { position }, rows);
                }
                self.mouse = position;
                match self.gesture.moved(position) {
                    Moved::Ignored => return outcome,
                    Moved::Started => {
                        if self.gesture.clicks() < 2
                            && let Some(press) = self.press.take()
                        {
                            self.selection = Some(Selection {
                                anchor: press.clone(),
                                head: press,
                            });
                            self.dragging = true;
                        } else if self.origin.is_some() {
                            self.dragging = true;
                        }
                    }
                    Moved::Dragging => {}
                }
                if self.dragging {
                    self.update_head(rows);
                    outcome = Outcome {
                        consumed: true,
                        changed: true,
                    };
                }
            }
            Pointer::Up { .. } => {
                let Some(released) = self.gesture.release() else {
                    return outcome;
                };
                if std::mem::take(&mut self.dragging) {
                    return Outcome {
                        consumed: true,
                        changed: true,
                    };
                }
                let extended = std::mem::take(&mut self.extended);
                if released.clicks == 1 && !released.dragged && !extended {
                    outcome.changed = self.clear();
                }
            }
        }
        outcome
    }

    /// Per frame: drops a selection whose rows are gone, scrolls while a drag
    /// sits near an edge, and hands the range to the painted texts. Returns
    /// the scroll speed, negative upwards.
    pub fn frame(
        &mut self,
        rows: &impl SelectRows<Key = K>,
        scroll: &impl ScrollableHandle,
        window: &mut Window,
    ) -> f32 {
        self.follow(rows);
        let mut speed = 0.;
        if self.dragging {
            let bounds = scroll.viewport();
            speed = edge_scroll(self.mouse.y, bounds.top(), bounds.bottom());
            if speed == 0. {
                self.scrolled_at = None;
            } else {
                let now = Instant::now();
                let dt = self
                    .scrolled_at
                    .replace(now)
                    .map_or(Duration::ZERO, |at| now.saturating_duration_since(at))
                    .min(MAX_SCROLL_STEP);
                let offset = scroll.offset();
                let max = scroll.max_offset();
                let y = (offset.y - px(speed * dt.as_secs_f32())).clamp(-max.y, px(0.));
                scroll.set_offset(point(offset.x, y));
                window.request_animation_frame();
            }
        } else {
            self.scrolled_at = None;
        }
        self.host.set_range(self.range(rows));
        speed
    }

    /// [`Self::frame`] for rows that do not scroll.
    pub fn frame_fixed(&mut self, rows: &impl SelectRows<Key = K>) {
        self.follow(rows);
        self.host.set_range(self.range(rows));
    }

    /// Drops a selection whose rows are gone; a drag goes on to the pointer.
    fn follow(&mut self, rows: &impl SelectRows<Key = K>) {
        let row_of = |key: &K| rows.row_of(key);
        if let Some(selection) = &self.selection
            && (selection.anchor.pos(&row_of).is_none() || selection.head.pos(&row_of).is_none())
        {
            self.selection = None;
            self.dragging = false;
        }
        if self.dragging {
            self.update_head(rows);
        }
    }

    /// Escape clears the selection; Copy copies it.
    pub fn key(&self, keystroke: &Keystroke) -> Option<KeyAction> {
        self.selection.as_ref()?;
        let m = &keystroke.modifiers;
        if keystroke.key == "escape" && !m.modified() {
            return Some(KeyAction::Clear);
        }
        ((m.platform || m.control) && !m.alt && !m.shift && keystroke.key == "c")
            .then_some(KeyAction::Copy)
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
#[path = "tests/row_select.rs"]
mod tests;
