//! A text tooltip: `.tooltip(Tooltip::text("…"))` on any stateful element.
//! Lines split on `\n`; the first is the title.

use gpui::{
    AnyView, App, AppContext, Context, FontWeight, IntoElement, ParentElement, Render,
    SharedString, Styled, Window, div, rems,
};

use crate::style::{Elevation, StyledExt, TextRole};
use crate::theme::ActiveTheme;

pub struct Tooltip {
    lines: Vec<SharedString>,
}

impl Tooltip {
    pub fn text(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
        let text: SharedString = text.into();
        move |_, cx| {
            let lines = text
                .split('\n')
                .map(|l| SharedString::from(l.to_string()))
                .collect();
            cx.new(|_| Tooltip { lines }).into()
        }
    }
}

impl Render for Tooltip {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let mut lines = self.lines.iter().cloned();
        div()
            .elevation(Elevation::Elevated, cx)
            .v_flex()
            .max_w(rems(24.))
            .px_2()
            .py_1()
            .gap_0p5()
            .text_role(TextRole::Caption)
            .children(lines.next().map(|title| {
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c.text.default)
                    .child(title)
            }))
            .children(lines.map(|line| div().text_color(c.text.muted).child(line)))
    }
}
