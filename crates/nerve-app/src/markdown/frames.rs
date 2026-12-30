//! Backgrounds of inline code spans, and the chips of images. GPUI paints a run's
//! background as a square box the full height of the line, so the runs carry
//! none and [`Framed`] paints each span as a short rounded box behind the text.

use std::ops::Range;

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, Hsla, InspectorElementId,
    LayoutId, Pixels, Point, SharedString, TextLayout, TextRun, TransformationMatrix, Window, fill,
    point, px, size,
};
use nerve_ui::IconName;

/// Height of a frame, in ems of the line's font size: the web's inline
/// `code` box, Iosevka's 1.18em content area at 0.9em plus 0.05rem padding
/// above and below. The line is taller (1.5), so the box stays close around
/// the glyphs.
const HEIGHT_EM: f32 = 1.17;
/// Corner radius.
const RADIUS: Pixels = px(3.);
/// The same for an image's chip, which looks like the composer's.
const CHIP_HEIGHT_EM: f32 = 1.35;
const CHIP_RADIUS: Pixels = px(4.);
/// The chip's icon and the space before it, in ems.
const ICON_EM: f32 = 0.85;
const ICON_LEFT_EM: f32 = 0.35;

/// A background behind a byte range of the text.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub range: Range<usize>,
    pub color: Hsla,
    pub chip: Option<Chip>,
}

/// What a frame that stands for an image has besides its background. The text
/// keeps room for the icon.
#[derive(Clone, Debug, PartialEq)]
pub struct Chip {
    pub border: Hsla,
    pub icon: Hsla,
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
                    chip: None,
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
        let em = if frame.chip.is_some() {
            CHIP_HEIGHT_EM
        } else {
            HEIGHT_EM
        };
        let height = (font_size * em).min(line);
        let inset = (line - height) / 2.;
        let text = self.layout.text();
        let glyphs = text[frame.range.clone()]
            .char_indices()
            .filter_map(|(offset, ch)| {
                let ix = frame.range.start + offset;
                Some((
                    self.layout.position_for_index(ix)?,
                    self.layout.position_for_index(ix + ch.len_utf8())?,
                ))
            });
        glyph_boxes(glyphs, bounds.left(), inset, height)
    }
}

/// The boxes covering glyphs, one per line, given each glyph's start and end
/// as `TextLayout::position_for_index` reports them. That reports an index at
/// a wrap boundary at the end of the line before it, so the first glyph of a
/// wrapped line starts there (`from` on the previous line, `to` on its own
/// line); such a glyph starts at `left` one line down instead. `inset` and
/// `height` place a box within its line.
fn glyph_boxes(
    glyphs: impl IntoIterator<Item = (Point<Pixels>, Point<Pixels>)>,
    left: Pixels,
    inset: Pixels,
    height: Pixels,
) -> Vec<Bounds<Pixels>> {
    let mut out: Vec<Bounds<Pixels>> = Vec::new();
    for (mut from, to) in glyphs {
        if to.y > from.y {
            from = point(left, to.y);
        }
        let top = from.y + inset;
        match out.last_mut() {
            Some(last) if last.origin.y == top => last.size.width = to.x - last.origin.x,
            _ => out.push(Bounds {
                origin: point(from.x, top),
                size: size(to.x - from.x, height),
            }),
        }
    }
    out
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
            let boxes = self.boxes(frame, font_size);
            let Some(chip) = &frame.chip else {
                for bounds in boxes {
                    window.paint_quad(fill(bounds, frame.color).corner_radii(RADIUS));
                }
                continue;
            };
            for bounds in &boxes {
                window.paint_quad(
                    fill(*bounds, frame.color)
                        .corner_radii(CHIP_RADIUS)
                        .border_widths(px(1.))
                        .border_color(chip.border),
                );
            }
            if let Some(first) = boxes.first() {
                let side = font_size * ICON_EM;
                let at = point(font_size * ICON_LEFT_EM, (first.size.height - side) / 2.);
                let _ = window.paint_svg(
                    Bounds::new(first.origin + at, size(side, side)),
                    SharedString::from(IconName::Image.path()),
                    None,
                    TransformationMatrix::unit(),
                    chip.icon,
                    cx,
                );
            }
        }
        self.child.paint(window, cx);
    }
}

#[cfg(test)]
#[path = "tests/frames.rs"]
mod tests;
