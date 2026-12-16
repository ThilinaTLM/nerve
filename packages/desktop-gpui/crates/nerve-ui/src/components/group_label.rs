use gpui::{App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, px};

use crate::style::{StyledExt, TextRole};
use crate::theme::ActiveTheme;

/// The quiet sentence-case caption above a group of rows. Never uppercase.
#[derive(IntoElement)]
pub struct GroupLabel {
    label: SharedString,
    count: Option<usize>,
}

impl GroupLabel {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            count: None,
        }
    }

    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }
}

impl RenderOnce for GroupLabel {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = &cx.theme().colors;
        div()
            .flex()
            .items_center()
            .gap_1()
            .px(px(8.))
            .pt(px(10.))
            .pb(px(2.))
            .text_role(TextRole::Caption)
            .text_color(c.muted_foreground)
            .child(self.label)
            .children(self.count.map(|n| n.to_string()))
    }
}
