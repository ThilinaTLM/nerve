//! A text tooltip: `.tooltip(Tooltip::text("…"))` on any stateful element.
//! Lines split on `\n`; the first is the title.

use gpui::{
    AnyView, App, AppContext, Context, FontWeight, IntoElement, ParentElement, Render,
    SharedString, Styled, Window, div, rems,
};

use crate::style::{Elevation, StyledExt, TextRole, h_flex, radius};
use crate::theme::ActiveTheme;

pub struct Tooltip {
    lines: Vec<SharedString>,
    shortcut: Option<SharedString>,
}

impl Tooltip {
    pub fn text(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
        Self::with_shortcut(text, None)
    }

    /// The text with a keyboard shortcut after its title ("Zoom in  +").
    pub fn with_shortcut(
        text: impl Into<SharedString>,
        shortcut: Option<SharedString>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView {
        let text: SharedString = text.into();
        move |_, cx| {
            let lines = text
                .split('\n')
                .map(|l| SharedString::from(l.to_string()))
                .collect();
            let shortcut = shortcut.clone();
            cx.new(|_| Tooltip { lines, shortcut }).into()
        }
    }
}

impl Render for Tooltip {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::perf_rendered!();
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
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c.text.default)
                            .child(title),
                    )
                    .children(self.shortcut.clone().map(|keys| {
                        div()
                            .px_1()
                            .rounded(radius::SM)
                            .border_1()
                            .border_color(c.border.default)
                            .text_color(c.text.muted)
                            .child(keys)
                    }))
            }))
            .children(lines.map(|line| div().text_color(c.text.muted).child(line)))
    }
}
