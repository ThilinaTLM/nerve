//! Text selection in the diff: one selectable text per diff row and side,
//! through `nerve_ui::selection`. Each side of a split layout has its own
//! [`Host`], so a drag starting in one column selects only that column and
//! copies only its lines (never the other side, never the +/− markers).

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{Bounds, Pixels, Point, px};
use nerve_ui::selection::{Gesture, Host, Moved, Pointer, Pos, Unit, extend_unit, local_range};

/// How far above or below text a press still starts a selection.
const PRESS_SLOP: Pixels = px(8.);

pub struct SelectState {
    /// One per side: 0 is the unified layout and the left column.
    pub hosts: [Rc<Host>; 2],
    /// The side the selection lives in.
    pub side: usize,
    /// Where the body was painted, to tell the split columns apart.
    pub bounds: Rc<Cell<Bounds<Pixels>>>,
    anchor_head: Option<(Pos, Pos)>,
    press: Option<Pos>,
    origin: Option<Range<Pos>>,
    unit: Unit,
    gesture: Gesture,
    dragging: bool,
    mouse: Point<Pixels>,
}

impl SelectState {
    pub fn new() -> Self {
        Self {
            hosts: [Host::new(), Host::new()],
            side: 0,
            bounds: Rc::default(),
            anchor_head: None,
            press: None,
            origin: None,
            unit: Unit::Char,
            gesture: Gesture::default(),
            dragging: false,
            mouse: Point::default(),
        }
    }

    pub fn clear(&mut self) -> bool {
        self.dragging = false;
        self.anchor_head.take().is_some()
    }

    /// The selected range, in order; `None` when empty.
    pub fn range(&self) -> Option<Range<Pos>> {
        let (a, b) = self.anchor_head?;
        (a != b).then(|| a.min(b)..a.max(b))
    }

    /// Hands the range to the painted texts of the right side.
    pub fn sync_hosts(&self) {
        let range = self.range();
        for (side, host) in self.hosts.iter().enumerate() {
            host.set_range(if side == self.side {
                range.clone()
            } else {
                None
            });
        }
    }

    fn update_head(&mut self) {
        let host = &self.hosts[self.side];
        let (Some(hit), Some((anchor, _))) = (host.hit(self.mouse), self.anchor_head) else {
            return;
        };
        self.anchor_head = Some(match (&self.origin, self.unit) {
            (Some(origin), unit) if unit != Unit::Char => {
                extend_unit(origin, &host.unit(&hit, unit))
            }
            _ => (anchor, hit.pos),
        });
    }

    /// Handles the mouse as reported by the layer around the rows; returns
    /// `(consumed, changed)`.
    pub fn pointer(&mut self, event: Pointer, split: bool) -> (bool, bool) {
        match event {
            Pointer::Down {
                position, clicks, ..
            } => {
                self.mouse = position;
                self.gesture.press(position, clicks);
                self.press = None;
                self.dragging = false;
                self.origin = None;
                self.unit = Unit::Char;
                let side = if split && position.x > self.bounds.get().center().x {
                    1
                } else {
                    0
                };
                let host = self.hosts[side].clone();
                let Some(hit) = host
                    .near_text(position, PRESS_SLOP)
                    .then(|| host.hit(position))
                    .flatten()
                else {
                    return (false, false);
                };
                if clicks >= 2 {
                    let unit = if clicks == 2 { Unit::Word } else { Unit::Block };
                    let range = host.unit(&hit, unit);
                    if range.start != range.end {
                        self.side = side;
                        self.unit = unit;
                        self.origin = Some(range.clone());
                        self.anchor_head = Some((range.start, range.end));
                        return (false, true);
                    }
                } else {
                    self.side = side;
                    self.press = Some(hit.pos);
                }
                (false, false)
            }
            Pointer::Move { position, pressed } => {
                if !self.gesture.is_pressed() {
                    return (false, false);
                }
                if !pressed {
                    return self.pointer(Pointer::Up { position }, split);
                }
                self.mouse = position;
                match self.gesture.moved(position) {
                    Moved::Ignored => (false, false),
                    Moved::Started | Moved::Dragging => {
                        if let Some(press) = self.press.take() {
                            self.anchor_head = Some((press, press));
                            self.dragging = true;
                        } else if self.origin.is_some() {
                            self.dragging = true;
                        }
                        if self.dragging {
                            self.update_head();
                        }
                        (self.dragging, self.dragging)
                    }
                }
            }
            Pointer::Up { .. } => {
                let Some(released) = self.gesture.release() else {
                    return (false, false);
                };
                if std::mem::take(&mut self.dragging) {
                    return (true, true);
                }
                if released.clicks == 1 && !released.dragged {
                    return (false, self.clear());
                }
                (false, false)
            }
        }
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
