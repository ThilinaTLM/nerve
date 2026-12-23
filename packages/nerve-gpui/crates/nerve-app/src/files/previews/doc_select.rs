//! Text selection across a Markdown document: `nerve_ui::selection` with the
//! document as one row (row 0, slot 0), so positions are byte offsets into
//! its source. The gestures are the transcript's: a drag past a few pixels
//! selects, double and triple click pick a word or a block, Shift+click
//! extends, a plain click or Escape clears, and a drag near an edge scrolls.
//! The controller never consumes a press, so links and buttons keep working.

use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

use gpui::{Pixels, Point, ScrollHandle, Window, point, px};
use nerve_ui::selection::{
    Gesture, Host, Moved, Pointer, Pos, Unit, edge_scroll, extend_unit, local_range,
};

use crate::markdown::MarkdownDoc;

/// How far above or below text a press still starts a selection.
const PRESS_SLOP: Pixels = px(8.);
/// Longest step the auto-scroll takes for one frame.
const MAX_SCROLL_STEP: Duration = Duration::from_millis(50);

pub struct DocSelect {
    pub host: Rc<Host>,
    selection: Option<(Pos, Pos)>,
    press: Option<Pos>,
    origin: Option<Range<Pos>>,
    unit: Unit,
    gesture: Gesture,
    dragging: bool,
    extended: bool,
    mouse: Point<Pixels>,
    scrolled_at: Option<Instant>,
}

/// What a pointer event did.
#[derive(Clone, Copy, Default)]
pub struct Outcome {
    /// No other listener sees the event (a drag ends without a click).
    pub consumed: bool,
    /// The selection changed: repaint.
    pub changed: bool,
}

impl DocSelect {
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

    pub fn range(&self) -> Option<Range<Pos>> {
        let (anchor, head) = self.selection?;
        match anchor.cmp(&head) {
            std::cmp::Ordering::Less => Some(anchor..head),
            std::cmp::Ordering::Greater => Some(head..anchor),
            std::cmp::Ordering::Equal => None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.range().is_none()
    }

    pub fn clear(&mut self) -> bool {
        self.dragging = false;
        self.selection.take().is_some()
    }

    /// Selects the whole document of `len` source bytes.
    pub fn select_all(&mut self, len: usize) {
        self.selection = Some((Pos::new(0, 0, 0), Pos::new(0, 0, len)));
    }

    fn set(&mut self, anchor: Pos, head: Pos) {
        self.selection = Some((anchor, head));
    }

    fn update_head(&mut self) {
        let Some(hit) = self.host.hit(self.mouse) else {
            return;
        };
        let Some((anchor, _)) = self.selection else {
            return;
        };
        match (&self.origin, self.unit) {
            (Some(origin), unit) if unit != Unit::Char => {
                let unit = self.host.unit(&hit, unit);
                let (anchor, head) = extend_unit(origin, &unit);
                self.set(anchor, head);
            }
            _ => self.set(anchor, hit.pos),
        }
    }

    pub fn pointer(&mut self, event: Pointer) -> Outcome {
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
                let host = self.host.clone();
                let hit = host
                    .near_text(position, PRESS_SLOP)
                    .then(|| host.hit(position))
                    .flatten();
                let Some(hit) = hit else {
                    return Outcome::default();
                };
                let mut changed = false;
                if clicks >= 2 {
                    let unit = if clicks == 2 { Unit::Word } else { Unit::Block };
                    let range = host.unit(&hit, unit);
                    if range.start != range.end {
                        self.unit = unit;
                        self.origin = Some(range.clone());
                        self.set(range.start, range.end);
                        changed = true;
                    }
                } else if shift && let Some((anchor, _)) = self.selection {
                    self.set(anchor, hit.pos);
                    self.extended = true;
                    changed = true;
                } else {
                    self.press = Some(hit.pos);
                }
                Outcome {
                    consumed: false,
                    changed,
                }
            }
            Pointer::Move { position, pressed } => {
                if !self.gesture.is_pressed() {
                    return Outcome::default();
                }
                if !pressed {
                    // The release happened outside the window.
                    return self.pointer(Pointer::Up { position });
                }
                self.mouse = position;
                match self.gesture.moved(position) {
                    Moved::Ignored => Outcome::default(),
                    Moved::Started => {
                        if self.gesture.clicks() < 2
                            && let Some(press) = self.press.take()
                        {
                            self.set(press, press);
                            self.dragging = true;
                        } else if self.origin.is_some() {
                            self.dragging = true;
                        }
                        self.drag_moved()
                    }
                    Moved::Dragging => self.drag_moved(),
                }
            }
            Pointer::Up { .. } => {
                let Some(released) = self.gesture.release() else {
                    return Outcome::default();
                };
                if std::mem::take(&mut self.dragging) {
                    return Outcome {
                        consumed: true,
                        changed: true,
                    };
                }
                let extended = std::mem::take(&mut self.extended);
                let changed =
                    released.clicks == 1 && !released.dragged && !extended && self.clear();
                Outcome {
                    consumed: false,
                    changed,
                }
            }
        }
    }

    fn drag_moved(&mut self) -> Outcome {
        if !self.dragging {
            return Outcome::default();
        }
        self.update_head();
        Outcome {
            consumed: true,
            changed: true,
        }
    }

    /// Per frame: follows the pointer while dragging, scrolls near an edge
    /// and hands the range to the painted texts.
    pub fn prepare(&mut self, scroll: &ScrollHandle, window: &mut Window) {
        if self.dragging {
            self.update_head();
            let viewport = scroll.bounds();
            let speed = edge_scroll(self.mouse.y, viewport.top(), viewport.bottom());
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
                let max = scroll.max_offset().y;
                let y = (offset.y - px(speed * dt.as_secs_f32())).clamp(-max, px(0.));
                scroll.set_offset(point(offset.x, y));
                window.request_animation_frame();
            }
        } else {
            self.scrolled_at = None;
        }
        self.host.set_range(self.range());
    }

    /// What Copy gives for the selection: the Markdown of what is fully
    /// selected, the plain text of the rest.
    pub fn selected_text(&self, source: &str, doc: &MarkdownDoc) -> Option<String> {
        let local = local_range(&self.range()?, 0, 0)?;
        let end = floor(source, local.end.min(source.len()));
        let start = floor(source, local.start.min(end));
        let text = doc.selected_text(start..end);
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_string())
    }
}

fn floor(text: &str, mut at: usize) -> usize {
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}
