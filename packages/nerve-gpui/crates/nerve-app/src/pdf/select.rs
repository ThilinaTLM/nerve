//! Text selection in a PDF: positions are (page, character index) into each
//! page's [`PageText`], so a selection survives zoom, scrolling and pages
//! leaving the screen. The gestures are the Markdown preview's: a drag past a
//! few pixels selects, double and triple click pick a word or a line,
//! Shift+click extends, a plain click clears, and a drag near an edge
//! scrolls. The view resolves window points to positions ([`Resolve`]).

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;

use gpui::{Pixels, Point, ScrollHandle, Window, point, px};
use nerve_ui::selection::{Gesture, Moved, Pointer, Unit, edge_scroll};
use nerve_ui::text_units::word_range_at;

use super::text::{CharKind, PageText, Rect};

/// A position in the document: before character `index` of page `page`.
/// [`END`] stands for the end of the page whatever its length.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextPos {
    pub page: usize,
    pub index: usize,
}

pub const END: usize = usize::MAX;

impl TextPos {
    pub fn new(page: usize, index: usize) -> Self {
        Self { page, index }
    }
}

/// How far from a line (page points) a press still counts as on text.
const ON_TEXT_SLOP: f32 = 2.0;

/// The character boundary nearest `point` (page points) and whether the
/// point is on a line; `None` when the page has no text.
pub fn hit_page(text: &PageText, point: (f32, f32)) -> Option<(usize, bool)> {
    let distance = |r: &Rect| {
        let dx = (r.x0 - point.0).max(point.0 - r.x1).max(0.0);
        let dy = (r.y0 - point.1).max(point.1 - r.y1).max(0.0);
        dx.hypot(dy)
    };
    let line = text
        .lines
        .iter()
        .min_by(|a, b| distance(&a.rect).total_cmp(&distance(&b.rect)))?;
    let along = |p: (f32, f32)| p.0 * line.dir.0 + p.1 * line.dir.1;
    let at = along(point);
    let index = line
        .chars
        .clone()
        .find(|&i| {
            let r = &text.chars[i].rect;
            along(((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0)) > at
        })
        .unwrap_or(line.chars.end);
    Some((index, distance(&line.rect) <= ON_TEXT_SLOP))
}

/// The characters of `unit` around `index`: a word, or the line.
pub fn unit_at(text: &PageText, index: usize, unit: Unit) -> Range<usize> {
    let index = index.min(text.chars.len());
    match unit {
        Unit::Char => index..index,
        Unit::Word => {
            // `index` is a boundary: past the middle of a word's last
            // letter it is the space after the word, which still means the word.
            let after_word = index > 0
                && text.text[text.byte_of(index - 1)..]
                    .chars()
                    .next()
                    .is_some_and(char::is_alphanumeric)
                && text.text[text.byte_of(index)..]
                    .chars()
                    .next()
                    .is_none_or(|c| !c.is_alphanumeric());
            let index = if after_word { index - 1 } else { index };
            let bytes = word_range_at(&text.text, text.byte_of(index));
            text.index_of_byte(bytes.start)..text.index_of_byte(bytes.end)
        }
        Unit::Block => text
            .lines
            .iter()
            .find(|l| l.chars.contains(&index) || l.chars.end == index)
            .map_or(index..index, |l| l.chars.clone()),
    }
}

/// The part of `range` on `page`, as character indices of a page with
/// `len` characters.
pub fn page_range(range: &Range<TextPos>, page: usize, len: usize) -> Option<Range<usize>> {
    if page < range.start.page || page > range.end.page {
        return None;
    }
    let start = if page == range.start.page {
        range.start.index.min(len)
    } else {
        0
    };
    let end = if page == range.end.page {
        range.end.index.min(len)
    } else {
        len
    };
    (start < end).then_some(start..end)
}

/// One rectangle per line for characters `range` (page points), for
/// highlights. Line breaks paint nothing.
pub fn range_rects(text: &PageText, range: Range<usize>) -> Vec<Rect> {
    text.lines
        .iter()
        .filter_map(|line| {
            let start = range.start.max(line.chars.start);
            let end = range.end.min(line.chars.end);
            text.chars
                .get(start..end)?
                .iter()
                .filter(|c| c.kind != CharKind::Break)
                .map(|c| c.rect)
                .reduce(Rect::union)
        })
        .collect()
}

/// The text Copy gives for `range`: pages joined by a blank line.
pub fn selected_text(range: &Range<TextPos>, load: impl Fn(usize) -> Arc<PageText>) -> String {
    let mut out = String::new();
    for page in range.start.page..=range.end.page {
        let text = load(page);
        let Some(local) = page_range(range, page, text.chars.len()) else {
            continue;
        };
        let part = text.slice(local).trim_end();
        if part.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(part);
    }
    out
}

/// Window points to positions, from the view's layout and cached text.
pub trait Resolve {
    /// The position nearest `at` and whether `at` is on text; `None` when
    /// the nearest page's text isn't loaded or it has none.
    fn hit(&self, at: Point<Pixels>) -> Option<(TextPos, bool)>;
    /// The `unit` (word or line) around `pos`.
    fn unit(&self, pos: TextPos, unit: Unit) -> Range<TextPos>;
}

/// Longest step the auto-scroll takes for one frame.
const MAX_SCROLL_STEP: Duration = Duration::from_millis(50);

/// What a pointer event did.
#[derive(Clone, Copy, Default)]
pub struct Outcome {
    /// No other listener sees the event (a drag ends without a click).
    pub consumed: bool,
    /// The selection changed: repaint.
    pub changed: bool,
}

#[derive(Default)]
pub struct PdfSelect {
    selection: Option<(TextPos, TextPos)>,
    press: Option<TextPos>,
    origin: Option<Range<TextPos>>,
    unit: Unit,
    gesture: Gesture,
    dragging: bool,
    extended: bool,
    mouse: Point<Pixels>,
    scrolled_at: Option<Instant>,
}

impl PdfSelect {
    pub fn range(&self) -> Option<Range<TextPos>> {
        let (anchor, head) = self.selection?;
        match anchor.cmp(&head) {
            std::cmp::Ordering::Less => Some(anchor..head),
            std::cmp::Ordering::Greater => Some(head..anchor),
            std::cmp::Ordering::Equal => None,
        }
    }

    pub fn clear(&mut self) -> bool {
        self.dragging = false;
        self.selection.take().is_some()
    }

    pub fn select_all(&mut self, pages: usize) {
        if pages > 0 {
            self.selection = Some((TextPos::new(0, 0), TextPos::new(pages - 1, END)));
        }
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    fn update_head(&mut self, resolve: &impl Resolve) {
        let Some((hit, _)) = resolve.hit(self.mouse) else {
            return;
        };
        let Some((anchor, _)) = self.selection else {
            return;
        };
        match &self.origin {
            Some(origin) if self.unit != Unit::Char => {
                let unit = resolve.unit(hit, self.unit);
                self.selection = Some(if unit.start < origin.start {
                    (origin.end, unit.start)
                } else {
                    (origin.start, unit.end.max(origin.end))
                });
            }
            _ => self.selection = Some((anchor, hit)),
        }
    }

    pub fn pointer(&mut self, event: Pointer, resolve: &impl Resolve) -> Outcome {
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
                let Some((hit, on_text)) = resolve.hit(position) else {
                    return Outcome::default();
                };
                let mut changed = false;
                if shift && let Some((anchor, _)) = self.selection {
                    self.selection = Some((anchor, hit));
                    self.extended = true;
                    changed = true;
                } else if !on_text {
                    // A press off the text only clears (on release).
                } else if clicks >= 2 {
                    let unit = if clicks == 2 { Unit::Word } else { Unit::Block };
                    let range = resolve.unit(hit, unit);
                    if range.start != range.end {
                        self.unit = unit;
                        self.origin = Some(range.clone());
                        self.selection = Some((range.start, range.end));
                        changed = true;
                    }
                } else {
                    self.press = Some(hit);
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
                    return self.pointer(Pointer::Up { position }, resolve);
                }
                self.mouse = position;
                match self.gesture.moved(position) {
                    Moved::Ignored => Outcome::default(),
                    Moved::Started => {
                        if self.gesture.clicks() < 2
                            && let Some(press) = self.press.take()
                        {
                            self.selection = Some((press, press));
                            self.dragging = true;
                        } else if self.origin.is_some() || self.extended {
                            self.dragging = true;
                        }
                        self.drag_moved(resolve)
                    }
                    Moved::Dragging => self.drag_moved(resolve),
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

    fn drag_moved(&mut self, resolve: &impl Resolve) -> Outcome {
        if !self.dragging {
            return Outcome::default();
        }
        self.update_head(resolve);
        Outcome {
            consumed: true,
            changed: true,
        }
    }

    /// Per frame: follows the pointer while dragging and scrolls near the
    /// top or bottom edge. Returns whether the view scrolled.
    pub fn prepare(
        &mut self,
        scroll: &ScrollHandle,
        resolve: &impl Resolve,
        window: &mut Window,
    ) -> bool {
        if !self.dragging {
            self.scrolled_at = None;
            return false;
        }
        self.update_head(resolve);
        let viewport = scroll.bounds();
        let speed = edge_scroll(self.mouse.y, viewport.top(), viewport.bottom());
        if speed == 0. {
            self.scrolled_at = None;
            return false;
        }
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
        true
    }
}

#[cfg(test)]
#[path = "tests/select.rs"]
mod tests;
