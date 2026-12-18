//! The shared loading indicator.
//!
//! The icon is painted once with a timed transformation; the window then
//! rotates the painted sprite before every present, phase-locked to the app's
//! animation clock. Nothing re-renders per frame, neither the spinner nor the
//! view that contains it (`with_animation` would notify the enclosing view
//! every frame). Under `App::reduce_motion` it stays still.

use gpui::{
    App, IntoElement, RenderOnce, Styled, TimedTransformation, Transformation, Window, svg,
};

use super::tokens::SPINNER_PERIOD;
use crate::icon::IconName;
use crate::label::TextColor;
use crate::style::IconSize;

#[derive(IntoElement)]
pub struct Spinner {
    size: IconSize,
    color: TextColor,
}

impl Spinner {
    pub fn new() -> Self {
        Self {
            size: IconSize::Small,
            color: TextColor::Muted,
        }
    }

    pub fn size(mut self, size: IconSize) -> Self {
        self.size = size;
        self
    }

    pub fn color(mut self, color: impl Into<TextColor>) -> Self {
        self.color = color.into();
        self
    }
}

impl Default for Spinner {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for Spinner {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        svg()
            .path(IconName::LoaderCircle.path())
            .flex_none()
            .size(self.size.rems())
            .text_color(self.color.hsla(cx))
            .with_timed_transformation(TimedTransformation::rotation(
                SPINNER_PERIOD,
                Transformation::default(),
            ))
    }
}
