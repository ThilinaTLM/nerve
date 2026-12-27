//! The breathing dot at the tail of streaming text (`stream-caret-breathe`):
//! scale 0.8↔1 and opacity 0.35↔1, a full breath per 1.1 s, ease-in-out each
//! way. Like the spinner, it is a timed sprite transformation, so it costs no
//! re-renders. The web draws it in the accent colour at 0.42em of the text;
//! under reduced motion it holds still at full size and 0.7 opacity.

use gpui::{
    App, Easing, IntoElement, Rems, RenderOnce, Styled, TimedTransformation, Transformation,
    Window, rems, size, svg,
};

use super::tokens::CARET_PERIOD;
use crate::label::TextColor;

const MIN_SCALE: f32 = 0.8;
const MIN_ALPHA: f32 = 0.35;
/// The web's reduced-motion caret (`opacity: 0.7`, no animation).
const STILL_ALPHA: f32 = 0.7;
/// 0.42em of `TextRole::Body`.
const DEFAULT_SIZE: f32 = 0.42 * crate::TextRole::Body.size().0;
const DOT: &[u8] =
    br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="12" fill="black"/></svg>"#;

#[derive(IntoElement)]
pub struct Caret {
    size: Rems,
    color: TextColor,
}

impl Caret {
    pub fn new() -> Self {
        Self {
            size: rems(DEFAULT_SIZE),
            color: TextColor::Accent,
        }
    }

    /// Diameter; the default suits body text (0.42em of 13 px).
    pub fn size(mut self, size: Rems) -> Self {
        self.size = size;
        self
    }

    pub fn color(mut self, color: impl Into<TextColor>) -> Self {
        self.color = color.into();
        self
    }
}

impl Default for Caret {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for Caret {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let dot = svg()
            .data(DOT)
            .flex_none()
            .size(self.size)
            .text_color(self.color.hsla(cx));
        if cx.reduce_motion() {
            return dot.with_transformation(Transformation::default().with_alpha(STILL_ALPHA));
        }
        dot.with_timed_transformation(
            TimedTransformation::new(CARET_PERIOD)
                .from(Transformation::scale(size(MIN_SCALE, MIN_SCALE)).with_alpha(MIN_ALPHA))
                .to(Transformation::scale(size(1., 1.)).with_alpha(1.))
                .with_easing(Easing::EaseInOut)
                .alternate(),
        )
    }
}
