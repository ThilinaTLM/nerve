//! The one way to embed a cached view.

use gpui::{
    AnyElement, AnyView, IntoElement, ParentElement as _, StyleRefinement, Styled as _, Window,
    div, relative,
};

/// [`cached_view`] filling its parent, which must have a definite size.
pub fn cached_fill(view: impl Into<AnyView>, window: &Window) -> AnyElement {
    let mut style = StyleRefinement::default();
    style.size.width = Some(relative(1.).into());
    style.size.height = Some(relative(1.).into());
    cached_view(view, style, window)
}

/// Embeds `view` so it renders only when it is notified or its bounds change.
///
/// `style` must give it a definite size: a cached view is not measured from
/// its contents. The view's root element must fill that size itself
/// (`size_full`), since the parent does not stretch it. Do not nest cached views; an outer one that renders also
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
