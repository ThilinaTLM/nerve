//! A text tooltip: `.tooltip(Tooltip::text("…"))` on any stateful element.
//! Lines split on `\n`; the first is the title.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyView, App, AppContext, Context, FontWeight, Hsla, IntoElement, ParentElement, Pixels,
    Render, SharedString, Styled, Task, TextRun, Window, div, px, rems,
};

use crate::style::{Elevation, FONT_SANS, StyledExt, TextRole, h_flex, radius};
use crate::theme::ActiveTheme;

pub struct Tooltip {
    lines: Vec<SharedString>,
    shortcut: Option<SharedString>,
    /// Keeps the text of a [`Tooltip::live`] current.
    _refresh: Option<Task<()>>,
}

fn lines(text: &str) -> Vec<SharedString> {
    text.split('\n')
        .map(|l| SharedString::from(l.to_string()))
        .collect()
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
            // Keys mean nothing to a finger.
            let shortcut = shortcut.clone().filter(|_| !crate::phone::touch_sizes());
            let lines = lines(&text);
            cx.new(|_| Tooltip {
                lines,
                shortcut,
                _refresh: None,
            })
            .into()
        }
    }

    /// A tooltip whose text is made when it opens and again every second: a
    /// running time.
    pub fn live(
        text: impl Fn(&App) -> String + 'static,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView {
        let text = Rc::new(text);
        move |_, cx| {
            let text = text.clone();
            cx.new(|cx| Tooltip {
                lines: lines(&text(cx)),
                shortcut: None,
                _refresh: Some(cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor().timer(Duration::from_secs(1)).await;
                        let alive = this.update(cx, |this: &mut Self, cx| {
                            this.lines = lines(&text(cx));
                            cx.notify();
                        });
                        if alive.is_err() {
                            break;
                        }
                    }
                })),
            })
            .into()
        }
    }
}

/// Horizontal padding (`px_2`) and border of the box, in px.
const PAD: f32 = 8.;
const BORDER: f32 = 1.;
const MAX_REMS: f32 = 24.;
/// Gap between the title and its shortcut (`gap_2`).
const GAP: f32 = 8.;
/// Slack for kerning and subpixel differences between measuring and laying
/// out: a line even 1px too wide wraps its last word or clips.
const SLACK: f32 = 4.;

impl Tooltip {
    /// The box of a tooltip with its own content (a hover card): the
    /// elevated surface, Outfit and the width cap. Tooltips are drawn in a
    /// layer outside the root, so they set their font themselves. Build the
    /// card from this, not from a bare `div`; plain text uses [`Tooltip::text`].
    pub fn surface(cx: &App) -> gpui::Div {
        div()
            .elevation(Elevation::Elevated, cx)
            .v_flex()
            .max_w(rems(MAX_REMS))
            .font_family(FONT_SANS)
    }

    /// The text width of the box: the widest line, capped at the maximum.
    /// An explicit width makes the text wrap and the box height agree; a
    /// `max_w` alone lets the box be measured wider than it is laid out,
    /// so wrapped lines overflow into the next.
    fn content_width(&self, window: &Window) -> Pixels {
        let size = TextRole::Caption.size().to_pixels(window.rem_size());
        let system = window.text_system();
        let measure = |text: &SharedString, weight: FontWeight| {
            let mut font = gpui::font(FONT_SANS);
            font.weight = weight;
            let run = TextRun {
                len: text.len(),
                font,
                color: Hsla::default(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            system.shape_line(text.clone(), size, &[run], None).width
        };
        let mut widest = px(0.);
        for (i, line) in self.lines.iter().enumerate() {
            let weight = if i == 0 {
                FontWeight::MEDIUM
            } else {
                FontWeight::NORMAL
            };
            let mut w = measure(line, weight);
            if i == 0
                && let Some(keys) = &self.shortcut
            {
                // Keys box: the text, `px_1` and a border.
                w += px(GAP + 8.) + measure(keys, FontWeight::NORMAL);
            }
            widest = widest.max(w);
        }
        let max = rems(MAX_REMS).to_pixels(window.rem_size()) - px(2. * (PAD + BORDER));
        (widest + px(SLACK)).ceil().min(max)
    }
}

impl Render for Tooltip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::perf_rendered!();
        let c = cx.theme().colors.clone();
        let width = self.content_width(window);
        let mut lines = self.lines.iter().cloned();
        div()
            .elevation(Elevation::Elevated, cx)
            .v_flex()
            .w(width + px(2. * (PAD + BORDER)))
            .px_2()
            .py_1()
            .gap_0p5()
            // The tooltip is drawn in its own layer, outside the root's font.
            .font_family(FONT_SANS)
            .text_role(TextRole::Caption)
            .children(lines.next().map(|title| {
                // The title shrinks and wraps; the keys keep their size.
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c.text.default)
                            .child(title),
                    )
                    .children(self.shortcut.clone().map(|keys| {
                        div()
                            .flex_none()
                            .px_1()
                            .rounded(radius::SM)
                            .border_1()
                            .border_color(c.border.default)
                            .text_color(c.text.muted)
                            .child(keys)
                    }))
            }))
            .children(lines.map(|line| {
                div()
                    .w_full()
                    .min_w_0()
                    .text_color(c.text.muted)
                    .child(line)
            }))
    }
}
