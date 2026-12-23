//! A run's status glyph (the web's `LaunchStatusIcon.svelte`): every state is
//! a circular glyph so the status column reads as one family; starting and
//! stopping spin, running and ready pulse.

use gpui::{
    App, Easing, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, TimedTransformation, Transformation, Window,
    div, prelude::FluentBuilder, svg,
};
use nerve_ui::motion::PULSE_PERIOD;
use nerve_ui::prelude::*;

use crate::launches::types::LaunchStatus;

/// How a status looks: its glyph (`None`: a spinner), tone and pulse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub icon: Option<IconName>,
    pub tone: Tone,
    pub pulse: bool,
}

/// `None` is a saved launch that never ran.
pub fn look(status: Option<LaunchStatus>) -> Look {
    let (icon, tone, pulse) = match status {
        None | Some(LaunchStatus::Unknown) => (Some(IconName::Circle), Tone::Neutral, false),
        Some(LaunchStatus::Starting | LaunchStatus::Stopping) => (None, Tone::Warning, false),
        Some(LaunchStatus::Running) => (Some(IconName::CirclePlay), Tone::Success, true),
        Some(LaunchStatus::Ready) => (Some(IconName::CircleDot), Tone::Success, true),
        Some(LaunchStatus::Completed) => (Some(IconName::CircleCheck), Tone::Neutral, false),
        Some(LaunchStatus::Failed) => (Some(IconName::CircleX), Tone::Destructive, false),
        Some(LaunchStatus::TimedOut) => (Some(IconName::CircleAlert), Tone::Destructive, false),
        Some(LaunchStatus::Cancelled) => (Some(IconName::CircleSlash), Tone::Neutral, false),
    };
    Look { icon, tone, pulse }
}

#[derive(IntoElement)]
pub struct StatusIcon {
    id: ElementId,
    status: Option<LaunchStatus>,
    /// The tooltip and accessible name.
    title: SharedString,
}

impl StatusIcon {
    pub fn new(
        id: impl Into<ElementId>,
        status: Option<LaunchStatus>,
        title: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            status,
            title: title.into(),
        }
    }
}

impl RenderOnce for StatusIcon {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = look(self.status);
        let color = cx.theme().status(look.tone).fg;
        let glyph = match look.icon {
            None => Spinner::new()
                .size(IconSize::Medium)
                .color(TextColor::Status(look.tone))
                .into_any_element(),
            Some(icon) if look.pulse => svg()
                .path(icon.path())
                .flex_none()
                .size(IconSize::Medium.rems())
                .text_color(color)
                .when(!cx.reduce_motion(), |el| {
                    el.with_timed_transformation(
                        TimedTransformation::new(PULSE_PERIOD)
                            .to(Transformation::alpha(0.4))
                            .with_easing(Easing::EaseInOut)
                            .alternate(),
                    )
                })
                .into_any_element(),
            Some(icon) => Icon::new(icon)
                .size(IconSize::Medium)
                .color(TextColor::Status(look.tone))
                .into_any_element(),
        };
        div()
            .id(self.id)
            .flex_none()
            .size(IconSize::Large.rems())
            .flex()
            .items_center()
            .justify_center()
            .child(glyph)
            .tooltip(Tooltip::text(self.title))
    }
}

#[cfg(test)]
#[path = "tests/status_icon.rs"]
mod tests;
