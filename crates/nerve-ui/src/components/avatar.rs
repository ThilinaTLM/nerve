//! `Avatar`: a person as the first letter of their name in a circle, the
//! web's `PrAvatar`. Decorative: the name is always written beside it.

use gpui::{
    App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div,
    prelude::FluentBuilder, rems,
};

use crate::style::{StyledExt, TextRole};
use crate::theme::ActiveTheme;

#[derive(IntoElement)]
pub struct Avatar {
    letter: SharedString,
    large: bool,
}

impl Avatar {
    /// An unknown person (a deleted account) shows "?".
    pub fn new(name: Option<&str>) -> Self {
        let letter: String = name
            .and_then(|name| name.chars().next())
            .map_or("?".into(), |ch| ch.to_uppercase().collect());
        Self {
            letter: letter.into(),
            large: false,
        }
    }

    /// 24px beside a card, instead of 16px in a line of text.
    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }
}

impl RenderOnce for Avatar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = &cx.theme().colors;
        div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(rems(if self.large { 1.5 } else { 1. }))
            .rounded_full()
            .bg(c.element.background)
            .text_color(c.text.muted)
            .map(|el| {
                el.text_role(if self.large {
                    TextRole::Ui
                } else {
                    TextRole::Caption
                })
            })
            .child(self.letter)
    }
}
