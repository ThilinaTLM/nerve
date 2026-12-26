//! The activity label's highlight sweep (`activity-shimmer`).
//!
//! The web clips a 300%-wide gradient to the text. GPUI has no
//! background-clip text and no per-glyph shader, so the sweep is rebuilt every
//! frame as per-character colours (`StyledText` highlights): each character
//! mixes the muted and the default text colour by its distance to a moving
//! band. The band is the web's: fully lit at its centre, fading to nothing
//! 0.36 label widths either side, travelling from -0.5 to 1.5 label widths
//! per 2.6 s with `cubic-bezier(0.4, 0, 0.6, 1)` (so it rests off-screen
//! between sweeps).
//!
//! Choice (compared with the web's shimmer and a pulsing-opacity fallback in
//! the motion demo): the sweep. The pulse is a different effect, and both
//! need a re-render per frame, because GPUI can animate only SVG sprites
//! (spinner, caret) without one, and `notify` also marks every ancestor view
//! dirty. The sweep re-renders on every frame, as the CSS animation paints:
//! a frame cap (`Animation::with_max_fps`) wakes on a timer and then waits
//! for the next frame, so a 30 fps cap rendered unevenly at about 20 fps and
//! the band visibly stepped from character to character. The shimmer lives
//! in its own keyed view, and the owner should keep the surrounding rows
//! cached views so their subtrees are reused while the label animates. A
//! shimmer scrolled out of the list is not rendered and costs nothing.
//!
//! Under `App::reduce_motion` the label is drawn static in the muted colour.

use gpui::{
    Animation, AnimationExt, App, Context, ElementId, HighlightStyle, Hsla, IntoElement,
    ParentElement, Render, RenderOnce, Rgba, SharedString, Styled, StyledText, Window, div,
};

use super::tokens::{SHIMMER_EASING, SHIMMER_PERIOD};
use crate::label::TextColor;
use crate::style::{StyledExt, TextRole};

/// Half-width of the lit band, in label widths.
const BAND_HALF_WIDTH: f32 = 0.36;

/// The band's centre in label widths at eased progress `e` (0..=1).
pub fn band_center(e: f32) -> f32 {
    2. * e - 0.5
}

/// Share (0..=1) of the lit colour for a character at `position` (0..=1).
pub fn band_weight(position: f32, center: f32) -> f32 {
    (1. - (position - center).abs() / BAND_HALF_WIDTH).max(0.)
}

/// Linear mix of two colours in sRGB.
pub fn mix(from: Hsla, to: Hsla, share: f32) -> Hsla {
    let (a, b) = (Rgba::from(from), Rgba::from(to));
    let lerp = |x: f32, y: f32| x + (y - x) * share;
    Hsla::from(Rgba {
        r: lerp(a.r, b.r),
        g: lerp(a.g, b.g),
        b: lerp(a.b, b.b),
        a: lerp(a.a, b.a),
    })
}

/// Per-character colour runs for the label at eased progress `e`. Characters
/// outside the band are left to the base colour.
pub fn highlights(
    text: &str,
    e: f32,
    base: Hsla,
    lit: Hsla,
) -> Vec<(std::ops::Range<usize>, HighlightStyle)> {
    let count = text.chars().count().max(1) as f32;
    let center = band_center(e);
    text.char_indices()
        .enumerate()
        .filter_map(|(index, (start, ch))| {
            let position = (index as f32 + 0.5) / count;
            let weight = band_weight(position, center);
            (weight > 0.).then(|| {
                (
                    start..start + ch.len_utf8(),
                    HighlightStyle {
                        color: Some(mix(base, lit, weight)),
                        ..Default::default()
                    },
                )
            })
        })
        .collect()
}

/// A label with the activity shimmer. It owns a small view keyed by `id`.
#[derive(IntoElement)]
pub struct Shimmer {
    id: ElementId,
    text: SharedString,
    role: TextRole,
    color: TextColor,
    lit: TextColor,
}

impl Shimmer {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            role: TextRole::Ui,
            color: TextColor::Muted,
            lit: TextColor::Default,
        }
    }

    pub fn role(mut self, role: TextRole) -> Self {
        self.role = role;
        self
    }

    /// The resting colour (the web's `--muted-foreground`).
    pub fn color(mut self, color: impl Into<TextColor>) -> Self {
        self.color = color.into();
        self
    }

    /// The colour at the band's centre (the web's `--foreground`).
    pub fn lit(mut self, color: impl Into<TextColor>) -> Self {
        self.lit = color.into();
        self
    }
}

impl RenderOnce for Shimmer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let view = window.use_keyed_state(self.id, cx, |_, _| ShimmerView::default());
        let (base, lit) = (self.color.hsla(cx), self.lit.hsla(cx));
        view.update(cx, |view, _| {
            view.text = self.text;
            view.role = self.role;
            view.base = base;
            view.lit = lit;
        });
        view
    }
}

struct ShimmerView {
    text: SharedString,
    role: TextRole,
    base: Hsla,
    lit: Hsla,
}

impl Default for ShimmerView {
    fn default() -> Self {
        Self {
            text: SharedString::default(),
            role: TextRole::Ui,
            base: Hsla::default(),
            lit: Hsla::default(),
        }
    }
}

impl Render for ShimmerView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        crate::perf_rendered!();
        let (text, base, lit) = (self.text.clone(), self.base, self.lit);
        div().text_role(self.role).text_color(base).with_animation(
            "shimmer",
            Animation::new(SHIMMER_PERIOD)
                .repeat()
                .with_easing(SHIMMER_EASING.easing()),
            move |el, e| {
                el.child(
                    StyledText::new(text.clone()).with_highlights(highlights(&text, e, base, lit)),
                )
            },
        )
    }
}

#[cfg(test)]
#[path = "tests/shimmer.rs"]
mod tests;
