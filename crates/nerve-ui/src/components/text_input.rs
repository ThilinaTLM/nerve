//! A single-line or short multi-line field around a [`TextArea`], with an
//! optional label, leading icon, hint and error (the ui-kit's `Input` and
//! field composites). The caller owns the `TextArea` entity.

use gpui::{
    AnyElement, App, Entity, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window,
    div, prelude::FluentBuilder, px, rems,
};

use super::form_field::field_box;
use crate::components::FormField;
use crate::icon::{Icon, IconName};
use crate::label::TextColor;
use crate::style::{ControlSize, IconSize, StyledExt, TextRole};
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

    /// Makes the field a [`FormField`] with this label.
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
        let line = TextRole::Ui.line_height();
        // One line makes the field as high as a large control; its border
        // takes 2px.
        let pad = rems((ControlSize::Large.height().0 - line.0 - 2. / 16.) / 2.);
        let handle = self.input.read(cx).focus_handle_ref().clone();
        let field = field_box(&handle, self.error.is_some(), window, cx)
            .items_start()
            .w_full()
            .py(pad)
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
            });
        if let Some(label) = self.label {
            return FormField::new(label)
                .control(field)
                .when_some(self.hint, FormField::hint)
                .error(self.error)
                .into_any_element();
        }
        let c = &cx.theme().colors;
        let (note, color) = match self.error {
            Some(error) => (Some(error), c.destructive.fg),
            None => (self.hint, c.text.muted),
        };
        div()
            .v_flex()
            .gap_1()
            .child(field)
            .when_some(note, |el, note| {
                el.child(
                    div()
                        .text_role(TextRole::Caption)
                        .text_color(color)
                        .child(note),
                )
            })
            .into_any_element()
    }
}
