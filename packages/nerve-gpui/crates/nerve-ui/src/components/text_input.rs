//! A bordered single-line or short multi-line field around a [`TextArea`],
//! with an optional label, leading icon, hint and error (the ui-kit's
//! `Input` and field composites). The caller owns the `TextArea` entity.

use gpui::{
    AnyElement, App, Entity, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, RenderOnce, SharedString, Styled, Window, div, prelude::FluentBuilder, px, rems,
};

use crate::focus::focus_on_mouse_down;
use crate::icon::{Icon, IconName};
use crate::label::TextColor;
use crate::style::{ControlSize, IconSize, StyledExt, TextRole, radius};
use crate::text_area::{EditingMenu, TextArea};
use crate::theme::ActiveTheme;

#[derive(IntoElement)]
pub struct TextInput {
    input: Entity<TextArea>,
    label: Option<SharedString>,
    icon: Option<IconName>,
    hint: Option<SharedString>,
    error: Option<SharedString>,
    /// Lines the field grows to before scrolling (1 = one line).
    max_lines: f32,
    /// Lines of height the field keeps when empty, as a textarea's `rows`.
    min_lines: f32,
    /// Controls at the end of the box (find options), one line tall.
    suffix: Option<AnyElement>,
}

impl TextInput {
    pub fn new(input: &Entity<TextArea>) -> Self {
        Self {
            input: input.clone(),
            label: None,
            icon: None,
            hint: None,
            error: None,
            max_lines: 1.,
            min_lines: 1.,
            suffix: None,
        }
    }

    /// Controls inside the box after the text, such as option toggles;
    /// keep them one line tall (18 px compact buttons).
    pub fn suffix(mut self, suffix: impl IntoElement) -> Self {
        self.suffix = Some(suffix.into_any_element());
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// A muted icon before the text, e.g. search.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A muted line under the field.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Shown under the field in the destructive tone; also tints the border.
    pub fn error(mut self, error: Option<impl Into<SharedString>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    /// Let the text wrap onto up to `lines` lines.
    pub fn max_lines(mut self, lines: f32) -> Self {
        self.max_lines = lines.max(1.);
        self
    }

    /// Keep at least `lines` lines of height, like a textarea's `rows`.
    pub fn min_lines(mut self, lines: f32) -> Self {
        self.min_lines = lines.max(1.);
        self
    }
}

impl RenderOnce for TextInput {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let focused = self
            .input
            .read(cx)
            .focus_handle_ref()
            .contains_focused(window, cx);
        let border = if self.error.is_some() {
            c.destructive.border
        } else if focused {
            c.border.focused
        } else {
            c.border.input
        };
        let line = TextRole::Ui.line_height();
        // As high as a button beside it, for a finger.
        let pad = if crate::phone::touch_sizes() {
            rems((ControlSize::Medium.height().0 - line.0) / 2.)
        } else {
            rems(0.25)
        };
        let handle = self.input.read(cx).focus_handle_ref().clone();
        div()
            .v_flex()
            .gap_1()
            .when_some(self.label, |el, label| {
                el.child(
                    div()
                        .text_role(TextRole::Ui)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.text.default)
                        .child(label),
                )
            })
            .child(
                div()
                    .h_flex()
                    .items_start()
                    .gap_1p5()
                    .px_2()
                    .py(pad)
                    .min_h(rems(1.5))
                    .rounded(radius::MD)
                    .border_1()
                    .border_color(border)
                    .bg(c.surface.well)
                    .text_role(TextRole::Ui)
                    .text_color(c.text.default)
                    // A click anywhere in the box (padding, the empty lines
                    // under the text) focuses the field, and no focusable
                    // ancestor (a transcript, a list) takes focus after it.
                    .on_mouse_down(MouseButton::Left, focus_on_mouse_down(handle))
                    .editing_menu(&self.input)
                    .when_some(self.icon, |el, icon| {
                        el.child(
                            div().h(line).h_flex().child(
                                Icon::new(icon)
                                    .size(IconSize::Small)
                                    .color(TextColor::Muted),
                            ),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h(rems(line.0 * self.min_lines))
                            .max_h(rems(line.0 * self.max_lines.max(self.min_lines)))
                            .overflow_hidden()
                            .child(self.input),
                    )
                    .when_some(self.suffix, |el, suffix| {
                        el.child(
                            div()
                                .h(line)
                                .flex_none()
                                .h_flex()
                                .gap_px()
                                .mr(px(-4.))
                                .child(suffix),
                        )
                    }),
            )
            .when_some(self.hint.filter(|_| self.error.is_none()), |el, hint| {
                el.child(
                    div()
                        .text_role(TextRole::Caption)
                        .text_color(c.text.muted)
                        .child(hint),
                )
            })
            .when_some(self.error, |el, error| {
                el.child(
                    div()
                        .text_role(TextRole::Caption)
                        .text_color(c.destructive.fg)
                        .child(error),
                )
            })
    }
}
