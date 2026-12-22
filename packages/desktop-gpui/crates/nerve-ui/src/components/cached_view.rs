//! The one way to embed a cached view.

use gpui::{
    AnyElement, AnyView, IntoElement, ParentElement as _, StyleRefinement, Styled as _, Window, div,
};

/// Embeds `view` so it renders only when it is notified or its bounds change.
///
/// `style` must give it a definite size: a cached view is not measured from
/// its contents. Do not nest cached views; an outer one that renders also
/// renders every cached view inside it.
///
/// GPUI drops the accessibility nodes of a view it replays, so while
/// accessibility is active the view is embedded uncached at the same size.
pub fn cached_view(
    view: impl Into<AnyView>,
    style: StyleRefinement,
    window: &Window,
) -> AnyElement {
    let view = view.into();
    if window.is_a11y_active() {
        let mut container = div();
        *container.style() = style;
        container.child(view).into_any_element()
    } else {
        view.cached(style).into_any_element()
    }
}
