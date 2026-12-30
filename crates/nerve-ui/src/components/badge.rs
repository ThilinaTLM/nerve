//! `Badge`: the one tinted chip (the web's `badgeVariants`): a tone, optional
//! icon and monospace text, and an optional click that makes it a link-like control
//! answering hover with a stronger tint of its own tone.

use gpui::{
    AnyElement, App, ClickEvent, Easing, ElementId, Hsla, InteractiveElement, IntoElement,
    ParentElement, Rems, RenderOnce, SharedString, StatefulInteractiveElement, Styled,
    TimedTransformation, Transformation, Window, div, prelude::FluentBuilder, rems, svg,
};

use crate::icon::{Icon, IconName};
use crate::motion::PULSE_PERIOD;

use crate::style::{ControlSize, IconSize, StyledExt, TextRole, radius};
use crate::theme::{ActiveTheme, Tone};

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// A small tinted chip in one tone.
#[derive(IntoElement)]
pub struct Badge {
    label: SharedString,
    text: Option<AnyElement>,
    icon: Option<IconName>,
    dot: Option<Hsla>,
    tone: Tone,
    mono: bool,
    action: Option<(ElementId, ClickHandler)>,
}

impl Badge {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            text: None,
            icon: None,
            dot: None,
            tone: Tone::Neutral,
            mono: false,
            action: None,
        }
    }

    /// Draws the label through `text`, e.g. one that can be selected.
    pub fn text(mut self, text: impl IntoElement) -> Self {
        self.text = Some(text.into_any_element());
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// An icon before the text, in the chip's tone.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A dot before the text in a colour that is data (a GitHub label's).
    pub fn dot(mut self, color: Hsla) -> Self {
        self.dot = Some(color);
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
            .when(self.mono, |el| el.font_mono())
            .when_some(self.icon, |el, icon| {
                el.gap_1()
                    .child(Icon::new(icon).size(IconSize::XSmall).color(tone.fg))
            })
            .when_some(self.dot, |el, color| {
                el.gap_1()
                    .child(div().flex_none().size(rems(0.5)).rounded_full().bg(color))
            });
        let text = (self.text).unwrap_or_else(|| self.label.clone().into_any_element());
        let Some((id, handler)) = self.action else {
            return base.child(text).into_any_element();
        };
        let (hover_bg, hover_fg) = if self.tone == Tone::Neutral {
            (c.text.default.opacity(0.15), c.text.default)
        } else {
            (tone.fg.opacity(0.15), tone.fg)
        };
        let focus = c.border.focused;
        base.id(id)
            .role(gpui::Role::Link)
            .aria_label(self.label)
            .tab_index(0)
            .cursor_pointer()
            .hover(move |st| st.bg(hover_bg).text_color(hover_fg))
            .focus_visible(move |st| st.border_1().border_color(focus))
            .on_click(handler)
            .child(text)
            .into_any_element()
    }
}

/// A status dot in one tone; `pulse` fades it in and out for work in
/// progress (the web's `StatusDot pulse`).
#[derive(IntoElement)]
pub struct StatusDot {
    tone: Tone,
    size: Rems,
    pulse: bool,
}

impl StatusDot {
    pub fn new(tone: Tone) -> Self {
        Self {
            tone,
            size: rems(0.375),
            pulse: false,
        }
    }

    pub fn size(mut self, size: Rems) -> Self {
        self.size = size;
        self
    }

    pub fn pulse(mut self, pulse: bool) -> Self {
        self.pulse = pulse;
        self
    }
}

impl RenderOnce for StatusDot {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tone = cx.theme().status(self.tone);
        if !self.pulse {
            return div()
                .flex_none()
                .size(self.size)
                .rounded_full()
                .bg(tone.fg)
                .into_any_element();
        }
        // An SVG with a timed alpha: the window fades the painted sprite, so
        // nothing re-renders per frame (as `Spinner`). Still under reduced
        // motion.
        svg()
            .path(IconName::Dot.path())
            .flex_none()
            .size(self.size)
            .text_color(tone.fg)
            .when(!cx.reduce_motion(), |el| {
                el.with_timed_transformation(
                    TimedTransformation::new(PULSE_PERIOD)
                        .to(Transformation::alpha(0.4))
                        .with_easing(Easing::EaseInOut)
                        .alternate(),
                )
            })
            .into_any_element()
    }
}
