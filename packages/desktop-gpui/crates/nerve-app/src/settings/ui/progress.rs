//! A determinate progress bar.

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, div, relative, rems,
};
use nerve_ui::prelude::*;

/// `fraction` is from 0 to 1.
pub fn progress_bar(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    fraction: f32,
    cx: &App,
) -> impl IntoElement {
    let c = &cx.theme().colors;
    let fraction = fraction.clamp(0., 1.);
    div()
        .id(id)
        .role(Role::ProgressIndicator)
        .aria_label(label.into())
        .aria_numeric_value(f64::from(fraction) * 100.)
        .w_full()
        .h(rems(0.375))
        .rounded_full()
        .overflow_hidden()
        .bg(c.border.variant)
        .child(div().h_full().w(relative(fraction)).bg(c.solid.accent))
}
