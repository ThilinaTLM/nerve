use gpui::prelude::FluentBuilder;
use gpui::{Div, ParentElement, Rems, Styled, div, rems};

use crate::components::rubber_band::RubberBand;
use crate::components::scrollbar::{ScrollableHandle, ScrollbarExt};

/// Space after the last row of a side panel's list, inside the scrolling
/// content. Lists apply it themselves (`list(..).pb(..)`,
/// `TreeView::bottom_padding`).
pub const PANEL_BODY_BOTTOM_PADDING: Rems = rems(0.5);

/// The scrolling body of a side panel (Conversations, Files, Git Changes):
/// fills the height left under the header, insets the content by 8px on
/// both sides and owns the scrollbar.
///
/// The scrollbar is absolutely positioned over the body, so it sits flush
/// against the panel's right edge while rows keep their inset and never
/// touch it. `content` is the list or tree; `handle` is its scroll handle
/// (`ListState`, `TreeView::scroll_handle`). The content draws no scrollbar
/// of its own and applies [`PANEL_BODY_BOTTOM_PADDING`] itself. The result
/// is a [`Div`], so callers add an id and an accessibility role.
pub fn panel_scroll_body<H: ScrollableHandle>(
    scrollbar_id: &'static str,
    handle: &H,
    content: impl gpui::IntoElement,
) -> Div {
    div()
        .flex_1()
        .min_h_0()
        .relative()
        .px_2()
        .map(|el| match crate::phone::touch_sizes() {
            true => el.child(RubberBand::new(
                gpui::SharedString::from(format!("{scrollbar_id}-band")),
                handle,
                content,
            )),
            false => el.child(content),
        })
        .vertical_scrollbar(scrollbar_id, handle)
}
