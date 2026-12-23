//! Selection marks: a round [`Checkbox`] (filled, with a check) for
//! multi-select rows and a [`Radio`] (ring with a dot) for single-select rows. They only draw the state; the row that
//! holds them owns the click, keyboard and accessibility role.

use gpui::{
    App, IntoElement, ParentElement, Rems, RenderOnce, Styled, Window, div, prelude::FluentBuilder,
    rems, svg,
};

use crate::icon::IconName;
use crate::style::{StyledExt, TextRole};
use crate::theme::ActiveTheme;

/// Box size: 14px, sized to sit on a `TextRole::Ui` line.
const SIZE: Rems = rems(0.875);

#[derive(Clone, Copy)]
enum Shape {
    /// A filled circle with a check.
    Check,
    /// A ring with a dot.
    Dot,
}

fn mark(shape: Shape, checked: bool, disabled: bool, cx: &App) -> impl IntoElement {
    let c = &cx.theme().colors;
    let (fill, border) = match (checked, disabled) {
        (true, false) => (Some(c.solid.accent), c.solid.accent),
        (true, true) => (Some(c.text.disabled), c.text.disabled),
        (false, false) => (None, c.border.input),
        (false, true) => (None, c.border.variant),
    };
    let on_fill = c.solid.on_accent;
    // A row-height box so the mark centres on the first line of text.
    div()
        .flex_none()
        .h(TextRole::Ui.line_height())
        .h_flex()
        .child(
            div()
                .size(SIZE)
                .flex_none()
                .h_flex()
                .justify_center()
                .border_1()
                .border_color(border)
                .map(|el| match shape {
                    Shape::Check => el
                        .rounded_full()
                        .when_some(fill, |el, fill| el.bg(fill))
                        .when(checked, |el| {
                            el.child(
                                svg()
                                    .path(IconName::Check.path())
                                    .size(rems(0.625))
                                    .text_color(on_fill),
                            )
                        }),
                    Shape::Dot => el.rounded_full().when_some(fill, |el, fill| {
                        el.child(div().size(rems(0.375)).rounded_full().bg(fill))
                    }),
                }),
        )
}

/// A round check mark for multi-select rows.
#[derive(IntoElement, Default)]
pub struct Checkbox {
    checked: bool,
    disabled: bool,
}

impl Checkbox {
    pub fn new(checked: bool) -> Self {
        Self {
            checked,
            disabled: false,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for Checkbox {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        mark(Shape::Check, self.checked, self.disabled, cx)
    }
}

/// A round mark for single-select rows.
#[derive(IntoElement, Default)]
pub struct Radio {
    checked: bool,
    disabled: bool,
}

impl Radio {
    pub fn new(checked: bool) -> Self {
        Self {
            checked,
            disabled: false,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for Radio {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        mark(Shape::Dot, self.checked, self.disabled, cx)
    }
}
