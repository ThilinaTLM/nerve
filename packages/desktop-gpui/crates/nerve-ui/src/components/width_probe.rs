//! `width_probe`: tells a view how wide one of its elements is, for layouts
//! that depend on the pane rather than the window.

use gpui::{App, IntoElement, Pixels, Styled, Window, canvas};

/// An invisible child that fills its `relative` parent and reports the
/// parent's width after every frame that draws it. Compare in `on_width` and
/// notify only when the layout changes.
pub fn width_probe(on_width: impl Fn(Pixels, &mut Window, &mut App) + 'static) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let width = bounds.size.width;
            window.defer(cx, move |window, cx| on_width(width, window, cx));
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}
