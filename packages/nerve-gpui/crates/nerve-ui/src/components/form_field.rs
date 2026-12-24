//! The parts of a form: [`field_box`], the one box every text field is drawn
//! in, and [`FormField`], a label with its control beside it.

use gpui::{
    AnyElement, App, Div, FocusHandle, InteractiveElement, IntoElement, MouseButton, ParentElement,
    RenderOnce, SharedString, Styled, Window, div, prelude::FluentBuilder, rems,
};

use crate::focus::focus_on_mouse_down;
use crate::style::{ControlSize, StyledExt, TextRole, radius};
use crate::theme::ActiveTheme;

/// The label column of a [`FormField`], in rem.
const LABEL_WIDTH: f32 = 7.;

/// The box of a text field: a tint without an outline, which shows only for
/// focus or an error. A click anywhere in it focuses the field, and no
/// focusable ancestor (a transcript, a list) takes focus after it.
pub(crate) fn field_box(focus: &FocusHandle, error: bool, window: &Window, cx: &App) -> Div {
    let c = &cx.theme().colors;
    let border = if error {
        c.destructive.border
    } else if focus.contains_focused(window, cx) {
        c.border.focused
    } else {
        gpui::transparent_black()
    };
    div()
        .h_flex()
        .min_h(ControlSize::Large.height())
        .px_2()
        .gap_1p5()
        .rounded(radius::MD)
        .border_1()
        .border_color(border)
        .bg(c.surface.field)
        .text_role(TextRole::Ui)
        .text_color(c.text.default)
        .on_mouse_down(MouseButton::Left, focus_on_mouse_down(focus.clone()))
}

/// A muted label with its control beside it, and a hint or error below the
/// control. On a phone, and for controls that need the full width
/// ([`Self::stacked`]), the label is above.
#[derive(IntoElement)]
pub struct FormField {
    label: SharedString,
    control: Option<AnyElement>,
    hint: Option<AnyElement>,
    error: Option<SharedString>,
    stacked: bool,
}

impl FormField {
    /// Keep the label short enough for one line of its column; say the rest
    /// in the hint.
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            control: None,
            hint: None,
            error: None,
            stacked: false,
        }
    }

    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }

    /// A muted line under the control.
    pub fn hint(mut self, hint: impl IntoElement) -> Self {
        self.hint = Some(hint.into_any_element());
        self
    }

    /// Replaces the hint.
    pub fn error(mut self, error: Option<impl Into<SharedString>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    /// The label above the control (long text, code).
    pub fn stacked(mut self) -> Self {
        self.stacked = true;
        self
    }
}

impl RenderOnce for FormField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = &cx.theme().colors;
        let stacked = self.stacked || crate::phone::is_phone(window);
        let (note, color) = match self.error {
            Some(error) => (Some(error.into_any_element()), c.destructive.fg),
            None => (self.hint, c.text.muted),
        };
        let label = div()
            .h_flex()
            .flex_none()
            .text_role(TextRole::Ui)
            .text_color(c.text.muted)
            .when(!stacked, |el| {
                el.w(rems(LABEL_WIDTH)).min_h(ControlSize::Large.height())
            })
            .child(div().min_w_0().child(self.label));
        let body = div()
            .v_flex()
            .min_w_0()
            .gap_1()
            .when(!stacked, |el| el.flex_1())
            .when_some(self.control, |el, control| {
                // As high as a field, so a switch or a few words line up with
                // the label.
                el.child(
                    div()
                        .v_flex()
                        .justify_center()
                        .min_h(ControlSize::Large.height())
                        .child(control),
                )
            })
            .when_some(note, |el, note| {
                el.child(
                    div()
                        .text_role(TextRole::Caption)
                        .text_color(color)
                        .child(note),
                )
            });
        div()
            .flex()
            .w_full()
            .min_w_0()
            .map(|el| {
                if stacked {
                    el.flex_col().gap_1()
                } else {
                    el.items_start().gap_3()
                }
            })
            .child(label)
            .child(body)
    }
}
