use gpui::{App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, px};

use crate::style::{StyledExt, TextRole, radius};
use crate::theme::{ActiveTheme, Tone};

/// A small tinted chip in one tone.
#[derive(IntoElement)]
pub struct Badge {
    label: SharedString,
    tone: Tone,
}

impl Badge {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            tone: Tone::Neutral,
        }
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
}

impl RenderOnce for Badge {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tone = cx.theme().tone(self.tone);
        div()
            .flex_none()
            .px(px(6.))
            .rounded(radius::SM)
            .bg(tone.subtle)
            .text_color(tone.base)
            .text_role(TextRole::Caption)
            .child(self.label)
    }
}

/// A status dot in one tone.
#[derive(IntoElement)]
pub struct StatusDot {
    tone: Tone,
}

impl StatusDot {
    pub fn new(tone: Tone) -> Self {
        Self { tone }
    }
}

impl RenderOnce for StatusDot {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tone = cx.theme().tone(self.tone);
        div().flex_none().size(px(6.)).rounded_full().bg(tone.base)
    }
}
