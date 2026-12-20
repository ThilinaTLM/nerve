//! Backgrounds of inline code spans and image alt text. GPUI paints a run's
//! background as a square box the full height of the line, so the runs carry
//! none and [`Framed`] paints each span as a short rounded box behind the text.

use std::ops::Range;

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, Hsla, InspectorElementId,
    LayoutId, Pixels, TextLayout, TextRun, Window, fill, point, px, size,
};

/// Height of a frame, in ems of the line's font size: the web's inline
/// `code` box, Iosevka's 1.18em content area at 0.9em plus 0.05rem padding
/// above and below. The line is taller (1.5), so the box stays close around
/// the glyphs.
const HEIGHT_EM: f32 = 1.17;
/// Corner radius.
const RADIUS: Pixels = px(3.);

/// A background behind a byte range of the text.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub range: Range<usize>,
    pub color: Hsla,
}

/// Moves the runs' backgrounds out of `runs` into frames; neighbouring runs
/// of one colour (a span and its padding) become one frame.
pub fn take_frames(runs: &mut [TextRun]) -> Vec<Frame> {
    let mut frames: Vec<Frame> = Vec::new();
    let mut at = 0;
    for run in runs {
        let end = at + run.len;
        if let Some(color) = run.background_color.take() {
            match frames.last_mut() {
                Some(last) if last.range.end == at && last.color == color => last.range.end = end,
                _ => frames.push(Frame {
                    range: at..end,
                    color,
                }),
            }
        }
        at = end;
    }
    frames
}

/// Text with its [`Frame`]s painted behind it.
pub struct Framed {
    pub child: AnyElement,
    pub layout: TextLayout,
    pub frames: Vec<Frame>,
}

impl Framed {
    /// The boxes of one frame: one per line it covers.
    fn boxes(&self, frame: &Frame, font_size: Pixels) -> Vec<Bounds<Pixels>> {
        let bounds = self.layout.bounds();
        let line = self.layout.line_height();
        let height = (font_size * HEIGHT_EM).min(line);
        let inset = (line - height) / 2.;
        let text = self.layout.text();
        let mut out: Vec<Bounds<Pixels>> = Vec::new();
        for (offset, ch) in text[frame.range.clone()].char_indices() {
            let ix = frame.range.start + offset;
            let (Some(from), Some(to)) = (
                self.layout.position_for_index(ix),
                self.layout.position_for_index(ix + ch.len_utf8()),
            ) else {
                continue;
            };
            // A character at the end of a wrapped line reports its end on
            // the next one: it ends one advance past its start instead.
            let right = if to.y == from.y {
                to.x
            } else {
                self.advance(&text, ix, ch.len_utf8())
                    .map_or(bounds.right(), |w| from.x + w)
            };
            match out.last_mut() {
                Some(last) if last.origin.y == from.y + inset => {
                    last.size.width = right - last.origin.x;
                }
                _ => out.push(Bounds {
                    origin: point(from.x, from.y + inset),
                    size: size(right - from.x, height),
                }),
            }
        }
        out
    }

    /// The advance of the `len` bytes at `ix`, from its unwrapped line.
    fn advance(&self, text: &str, ix: usize, len: usize) -> Option<Pixels> {
        let line = self.layout.line_layout_for_index(ix)?;
        let start = text[..ix].rfind('\n').map_or(0, |n| n + 1);
        let local = ix - start;
        let line = &line.unwrapped_layout;
        Some(line.x_for_index(local + len) - line.x_for_index(local))
    }
}

impl Element for Framed {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let font_size = window.text_style().font_size.to_pixels(window.rem_size());
        for frame in &self.frames {
            for bounds in self.boxes(frame, font_size) {
                window.paint_quad(fill(bounds, frame.color).corner_radii(RADIUS));
            }
        }
        self.child.paint(window, cx);
    }
}

#[cfg(test)]
#[path = "tests/frames.rs"]
mod tests;
