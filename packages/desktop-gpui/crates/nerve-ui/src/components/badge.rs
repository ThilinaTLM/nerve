//! `Badge`: the one tinted chip (the web's `badgeVariants`): a tone, optional
//! monospace text, and an optional click that makes it a link-like control
//! answering hover with a stronger tint of its own tone.

use gpui::{
    App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, rems,
};

use crate::style::{ControlSize, StyledExt, TextRole, radius};
use crate::theme::{ActiveTheme, Tone};

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// A small tinted chip in one tone.
#[derive(IntoElement)]
pub struct Badge {
    label: SharedString,
    tone: Tone,
    mono: bool,
    action: Option<(ElementId, ClickHandler)>,
}

impl Badge {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            tone: Tone::Neutral,
            mono: false,
            action: None,
        }
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Set the text in the monospace face.
    pub fn mono(mut self, mono: bool) -> Self {
        self.mono = mono;
        self
    }

    /// Make the chip a focusable link that runs `handler` on click.
    pub fn on_click(
        mut self,
        id: impl Into<ElementId>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some((id.into(), Box::new(handler)));
        self
    }
}

impl RenderOnce for Badge {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let tone = theme.status(self.tone);
        let c = &theme.colors;
        let base = div()
            .h_flex()
            .flex_none()
            .h(ControlSize::Compact.height())
            .px_1p5()
            .rounded(radius::MD)
            .bg(tone.background)
            .text_color(tone.fg)
            .text_role(TextRole::Caption)
            .whitespace_nowrap()
            .when(self.mono, |el| el.font_mono());
        let Some((id, handler)) = self.action else {
            return base.child(self.label).into_any_element();
        };
        let (hover_bg, hover_fg) = if self.tone == Tone::Neutral {
            (c.text.default.opacity(0.15), c.text.default)
        } else {
            (tone.fg.opacity(0.15), tone.fg)
        };
        let focus = c.border.focused;
        base.id(id)
            .role(gpui::Role::Link)
            .aria_label(self.label.clone())
            .tab_index(0)
            .cursor_pointer()
            .hover(move |st| st.bg(hover_bg).text_color(hover_fg))
            .focus_visible(move |st| st.border_1().border_color(focus))
            .on_click(handler)
            .child(self.label)
            .into_any_element()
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
        let tone = cx.theme().status(self.tone);
        div()
            .flex_none()
            .size(rems(0.375))
            .rounded_full()
            .bg(tone.fg)
    }
}
