//! Text with a semantic colour and a type role.

use gpui::{
    App, FontWeight, Hsla, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window,
    div, prelude::FluentBuilder,
};

use crate::style::{StyledExt, TextRole};
use crate::theme::{ActiveTheme, Tone};

/// A foreground colour by meaning. Views pick one of these, never an `Hsla`;
/// `Custom` exists for the rare colour that is data (e.g. a project colour).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum TextColor {
    #[default]
    Default,
    Muted,
    Placeholder,
    Disabled,
    Accent,
    Status(Tone),
    Custom(Hsla),
}

impl TextColor {
    pub fn hsla(self, cx: &App) -> Hsla {
        let t = &cx.theme().colors.text;
        match self {
            TextColor::Default => t.default,
            TextColor::Muted => t.muted,
            TextColor::Placeholder => t.placeholder,
            TextColor::Disabled => t.disabled,
            TextColor::Accent => t.accent,
            TextColor::Status(tone) => cx.theme().status(tone).fg,
            TextColor::Custom(c) => c,
        }
    }
}

impl From<Hsla> for TextColor {
    fn from(c: Hsla) -> Self {
        TextColor::Custom(c)
    }
}

impl From<Tone> for TextColor {
    fn from(tone: Tone) -> Self {
        TextColor::Status(tone)
    }
}

/// One run of text in a type role and colour. Truncates with an ellipsis
/// when `truncate` is set.
#[derive(IntoElement)]
pub struct Label {
    text: SharedString,
    role: TextRole,
    color: TextColor,
    weight: Option<FontWeight>,
    truncate: bool,
    mono: bool,
}

impl Label {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            role: TextRole::Ui,
            color: TextColor::Default,
            weight: None,
            truncate: false,
            mono: false,
        }
    }

    pub fn role(mut self, role: TextRole) -> Self {
        self.role = role;
        self
    }

    pub fn color(mut self, color: impl Into<TextColor>) -> Self {
        self.color = color.into();
        self
    }

    pub fn weight(mut self, weight: FontWeight) -> Self {
        self.weight = Some(weight);
        self
    }

    pub fn truncate(mut self) -> Self {
        self.truncate = true;
        self
    }

    /// The monospace face at the role's size (paths, ids).
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }
}

impl RenderOnce for Label {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let weight = self.weight.or(match self.role {
            TextRole::Heading => Some(FontWeight::MEDIUM),
            _ => None,
        });
        div()
            .text_role(self.role)
            .text_color(self.color.hsla(cx))
            .when_some(weight, |el, w| el.font_weight(w))
            .when(self.mono, |el| el.font_mono())
            .when(self.truncate, |el| {
                el.min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
            })
            .child(self.text)
    }
}
