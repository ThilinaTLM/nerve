//! The decoration layer over the list: indent guides and sticky ancestor
//! rows, drawn in one element that the uniform list lays out after its rows.

use std::ops::Range;

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, Entity, GlobalElementId, Hsla, InspectorElementId,
    LayoutId, Pixels, Point, Style, UniformListDecoration, Window, fill, point, px, size,
};

use super::guides::{self, Guide};
use super::model::TreeKey;
use super::view::TreeView;

/// Hands the list's frame geometry to the view.
pub(super) struct TreeDecoration<K: TreeKey> {
    pub entity: Entity<TreeView<K>>,
}

impl<K: TreeKey> UniformListDecoration for TreeDecoration<K> {
    fn compute(
        &self,
        visible_range: Range<usize>,
        bounds: Bounds<Pixels>,
        scroll_offset: Point<Pixels>,
        item_height: Pixels,
        item_count: usize,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        self.entity.update(cx, |view, cx| {
            view.decoration(
                Frame {
                    visible_range,
                    bounds,
                    scroll_offset,
                    item_height,
                    item_count,
                },
                window,
                cx,
            )
        })
    }
}

pub(super) struct Frame {
    pub visible_range: Range<usize>,
    /// The list's origin already includes the scroll offset.
    pub bounds: Bounds<Pixels>,
    pub scroll_offset: Point<Pixels>,
    pub item_height: Pixels,
    pub item_count: usize,
}

/// One painted guide segment.
pub(super) struct Line {
    pub bounds: Bounds<Pixels>,
    pub color: Hsla,
}

pub(super) struct GuideStyle {
    pub indent: Pixels,
    pub left: Pixels,
    pub color: Hsla,
    pub active: Hsla,
}

/// The guide lines for the rows in `frame`.
pub(super) fn guide_lines(
    guides: &[Guide],
    frame: &Frame,
    style: &GuideStyle,
    active: Option<(usize, usize)>,
) -> Vec<Line> {
    guides
        .iter()
        .map(|g| {
            let is_active = active == Some((g.x, g.start));
            Line {
                bounds: Bounds::new(
                    point(
                        frame.bounds.origin.x + style.left + style.indent * g.x as f32,
                        frame.bounds.origin.y + frame.item_height * g.start as f32,
                    ),
                    size(px(1.), frame.item_height * g.len as f32),
                ),
                color: if is_active { style.active } else { style.color },
            }
        })
        .collect()
}

/// The guides for the visible rows (with one look-ahead row, as Zed does).
pub(super) fn visible_guides(
    depths: impl FnOnce(Range<usize>) -> Vec<usize>,
    frame: &Frame,
) -> Vec<Guide> {
    let mut range = frame.visible_range.clone();
    let trailing = range.end < frame.item_count;
    if trailing {
        range.end += 1;
    }
    let depths = depths(range.clone());
    guides::indent_guides(&depths, range.start, trailing)
}

/// What the list paints after its rows.
pub(super) struct DecorationElement {
    pub lines: Vec<Line>,
    /// Pinned rows, innermost first, so the outermost is on top and wins
    /// the pointer where a sliding row passes under it.
    pub sticky: Vec<AnyElement>,
    /// Guide stubs through the pinned rows.
    pub sticky_lines: Vec<Line>,
}

impl Element for DecorationElement {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (window.request_layout(Style::default(), [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _: &mut (),
        _window: &mut Window,
        _cx: &mut App,
    ) {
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
        for line in &self.lines {
            window.paint_quad(fill(window.pixel_snap_bounds(line.bounds), line.color));
        }
        for element in &mut self.sticky {
            element.paint(window, cx);
        }
        for line in &self.sticky_lines {
            window.paint_quad(fill(window.pixel_snap_bounds(line.bounds), line.color));
        }
    }
}
