//! A labelled value (the web's `EntityRow`): muted label, foreground value.

use gpui::{App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, rems};
use nerve_ui::prelude::*;

#[derive(IntoElement)]
pub struct EntityRow {
    label: SharedString,
    value: SharedString,
}

impl EntityRow {
    pub fn new(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
        }
    }
}

impl RenderOnce for EntityRow {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .h_flex()
            .w_full()
            .items_start()
            .gap_3()
            .py_1p5()
            .text_role(TextRole::Ui)
            .child(
                div()
                    .w(rems(6.5))
                    .flex_none()
                    .text_color(cx.theme().colors.text.muted)
                    .child(self.label),
            )
            .child(div().flex_1().min_w_0().child(self.value))
    }
}
