//! `DiffStat`: added and removed line counts, "+277 −88".

use gpui::{App, IntoElement, ParentElement, RenderOnce, Styled, Window, div};

use crate::style::h_flex;
use crate::theme::ActiveTheme;

#[derive(IntoElement)]
pub struct DiffStat {
    additions: u64,
    deletions: u64,
}

impl DiffStat {
    pub fn new(additions: u64, deletions: u64) -> Self {
        Self {
            additions,
            deletions,
        }
    }
}

impl RenderOnce for DiffStat {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = &cx.theme().colors;
        h_flex()
            .flex_none()
            .gap_1()
            .child(
                div()
                    .text_color(c.success.fg)
                    .child(format!("+{}", self.additions)),
            )
            .child(
                div()
                    .text_color(c.destructive.fg)
                    .child(format!("\u{2212}{}", self.deletions)),
            )
    }
}
