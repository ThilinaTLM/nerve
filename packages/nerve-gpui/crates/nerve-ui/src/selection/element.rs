//! [`Selectable`]: a text element that joins the selection. It registers its
//! layout with the [`Host`], paints the selected part behind the text, and
//! shows the text cursor.

use std::ops::Range;

use gpui::{
    AnyElement, App, Bounds, CursorStyle, Element, ElementId, GlobalElementId, Hitbox,
    HitboxBehavior, InspectorElementId, LayoutId, Pixels, SharedString, TextAlign, TextLayout,
    Window, fill, point, px, size,
};

use super::host::{Piece, TextSlot};
use super::map::SourceMap;
use super::model::{TextKind, local_range};
use crate::theme::ActiveTheme;

/// The visual rows a box around the text shows; the rest is clipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rows {
    First(usize),
    Last(usize),
}

pub struct Selectable {
    child: AnyElement,
    layout: TextLayout,
    slot: TextSlot,
    kind: TextKind,
    text: SharedString,
    map: SourceMap,
    cursor: CursorStyle,
    rows: Option<Rows>,
}

impl Selectable {
    /// `child` shows `text` through `layout` (a `StyledText`'s layout);
    /// `map` says where each rendered byte came from in the slot's source.
    pub fn new(
        child: AnyElement,
        layout: TextLayout,
        slot: TextSlot,
        kind: TextKind,
        text: impl Into<SharedString>,
        map: SourceMap,
    ) -> Self {
        Self {
            child,
            layout,
            slot,
            kind,
            text: text.into(),
            map,
            cursor: CursorStyle::IBeam,
            rows: None,
        }
    }

    /// The rows its box shows, so that the others are not copied.
    pub fn rows(mut self, rows: Option<Rows>) -> Self {
        self.rows = rows;
        self
    }

    /// The mouse cursor over the text, e.g. the pointing hand on a link.
    pub fn cursor(mut self, cursor: CursorStyle) -> Self {
        self.cursor = cursor;
        self
    }
}

impl Element for Selectable {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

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
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        self.child.prepaint(window, cx);
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let layout_bounds = self.layout.bounds();
        let visible = layout_bounds.intersect(&window.content_mask().bounds);
        let host = &self.slot.scope.host;
        let (row, slot) = (self.slot.scope.row, self.slot.slot);
        host.register(Piece {
            row,
            slot,
            kind: self.kind,
            layout: self.layout.clone(),
            bounds: visible,
            text: self.text.clone(),
            map: self.map.clone(),
            shown: self
                .rows
                .map_or(0..self.text.len(), |rows| shown(rows, &self.layout)),
            tight: self.slot.tight,
        });
        let align = window.text_style().text_align;
        // Located also out of view, so the view can scroll there.
        let reading = host
            .reading()
            .and_then(|range| local_range(&range, row, slot))
            .map(|local| self.map.text_range(local))
            .filter(|rendered| !rendered.is_empty())
            .map(|rendered| selection_quads(&self.layout, rendered, align))
            .unwrap_or_default();
        for quad in &reading {
            host.add_reading_bounds(*quad);
        }
        // Most of a long message, and rows in the list's overdraw, are
        // scrolled out of view.
        if visible.is_empty() {
            return;
        }
        if host.reading_painted() {
            let color = cx.theme().colors.text_selection;
            for quad in reading {
                window.paint_quad(fill(quad, color));
            }
        }
        if let Some(range) = host.range()
            && let Some(local) = local_range(&range, row, slot)
        {
            let rendered = self.map.text_range(local);
            if !rendered.is_empty() {
                let color = cx.theme().colors.text_selection;
                for quad in selection_quads(&self.layout, rendered, align) {
                    window.paint_quad(fill(quad, color));
                }
            }
        }
        window.set_cursor_style(self.cursor, hitbox);
        self.child.paint(window, cx);
    }
}

/// Byte ranges of the visual (wrapped) lines of a layout, in order.
pub fn visual_lines(layout: &TextLayout) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let mut base = 0;
    for line in layout.line_layouts() {
        let mut start = 0;
        for boundary in &line.wrap_boundaries {
            let run = &line.unwrapped_layout.runs[boundary.run_ix];
            let end = run.glyphs[boundary.glyph_ix].index;
            lines.push(base + start..base + end);
            start = end;
        }
        lines.push(base + start..base + line.len());
        base += line.len() + 1;
    }
    lines
}

/// The bytes in the `rows` of a layout.
fn shown(rows: Rows, layout: &TextLayout) -> Range<usize> {
    let lines = visual_lines(layout);
    let range = match rows {
        Rows::First(n) => 0..n.min(lines.len()),
        Rows::Last(n) => lines.len().saturating_sub(n)..lines.len(),
    };
    match &lines[range] {
        [] => 0..0,
        [only] => only.clone(),
        [first, .., last] => first.start..last.end,
    }
}

/// One rectangle per visual line the rendered range `range` touches.
fn selection_quads(
    layout: &TextLayout,
    range: Range<usize>,
    align: TextAlign,
) -> Vec<Bounds<Pixels>> {
    let bounds = layout.bounds();
    let line_height = layout.line_height();
    let mut quads = Vec::new();
    for (ix, line) in visual_lines(layout).into_iter().enumerate() {
        let start = range.start.max(line.start);
        let end = range.end.min(line.end);
        if start >= end {
            continue;
        }
        let x_at = |index: usize| -> Pixels {
            if index == line.start {
                px(0.)
            } else {
                layout
                    .position_for_index(index)
                    .map_or(px(0.), |p| p.x - bounds.origin.x)
            }
        };
        // Centred and right-aligned text is shifted by the line's slack.
        let width = x_at(line.end);
        let slack = (bounds.size.width - width).max(px(0.));
        let shift = match align {
            TextAlign::Left => px(0.),
            TextAlign::Center => slack / 2.,
            TextAlign::Right => slack,
        };
        let (x0, x1) = (x_at(start) + shift, x_at(end) + shift);
        quads.push(Bounds {
            origin: point(
                bounds.origin.x + x0,
                bounds.origin.y + line_height * ix as f32,
            ),
            size: size(x1 - x0, line_height),
        });
    }
    quads
}
