use gpui::{
    App, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div,
    rems,
};

use crate::style::StyledExt;
use crate::theme::ActiveTheme;

/// The small uppercase caption above a group of rows, with an optional count.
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
        let muted = cx.theme().colors.text.muted;
        div()
            .h_flex()
            .gap_1p5()
            .px_2()
            .pt_2p5()
            .pb_1()
            .text_size(rems(0.6875))
            .line_height(rems(1.))
            .text_color(muted)
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(SharedString::from(self.label.to_uppercase())),
            )
            .children(self.count.map(|n| n.to_string()))
    }
}
