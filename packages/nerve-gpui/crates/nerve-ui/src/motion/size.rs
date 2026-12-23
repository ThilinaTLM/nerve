//! `AnimatedSize`: springs its own height toward its content's.
//!
//! The content is laid out at its natural height inside a clipped box whose
//! height follows a critically damped `Spring`. The natural height is read
//! from the content's prepaint bounds, so the box lags a content change by
//! one frame (it shows the old height, then starts moving) instead of ever
//! showing a jump. State is keyed by the element id, so it carries over while
//! the element is rendered every frame and starts fresh otherwise.
//!
//! Frames are requested only while the spring moves. Inside gpui's `list`
//! the list re-lays-out visible rows every frame, so a growing row needs no
//! list support while visible. List owners call `remeasure_items` from
//! `on_settled`, so cached heights are right once it rests. A row that
//! stopped being rendered mid-motion (scrolled off) resumes by snapping to
//! its target (and reporting settled) when it is next rendered. A change made
//! while the row is off-screen (a bulk expand) should not play when it is
//! scrolled to: the owner renders such rows with `animate(false)`, which snaps
//! to the target and reports settled at once.

use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

use gpui::{
    AnyElement, App, Div, ElementId, IntoElement, ParentElement, RenderOnce, StyleRefinement,
    Styled, Window, div, prelude::FluentBuilder, px,
};

use super::spring::Spring;
use super::tokens::MotionProfile;

/// A moving spring that was not stepped for this long was not on screen.
pub const STALE_AFTER: Duration = Duration::from_millis(250);
/// The first step of a motion from rest: one frame at 60 Hz.
const FIRST_STEP_MS: f32 = 1000. / 60.;
/// Smaller changes in natural size are layout noise.
const SIZE_EPSILON: f32 = 0.01;

/// The pure state machine behind `AnimatedSize`.
#[derive(Debug, Default)]
pub struct SizeState {
    spring: Option<Spring>,
    natural: Option<f32>,
    width: f32,
    last_step: Option<Instant>,
    moving: bool,
    snap_next: bool,
}

/// What a frame renders.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SizeFrame {
    /// The box height; `None` until the content has been measured.
    pub height: Option<f32>,
    /// A further frame is needed.
    pub moving: bool,
    /// The spring came to rest on this frame, after moving or after a
    /// retarget that snapped.
    pub settled: bool,
}

impl SizeState {
    /// Record the content's measured size. True when it changed enough that
    /// another frame is needed. A change of width snaps rather than animates:
    /// a resize reflows text, which is not a height change worth following.
    pub fn observe(&mut self, height: f32, width: f32) -> bool {
        let changed = self
            .natural
            .is_none_or(|natural| (natural - height).abs() > SIZE_EPSILON);
        let resized = (self.width - width).abs() > SIZE_EPSILON;
        self.natural = Some(height);
        self.width = width;
        self.snap_next |= resized && self.spring.is_some();
        changed
    }

    pub fn advance(
        &mut self,
        now: Instant,
        collapsed: bool,
        profile: MotionProfile,
        animate: bool,
        reduce_motion: bool,
    ) -> SizeFrame {
        let target = if collapsed { Some(0.) } else { self.natural };
        let Some(target) = target else {
            return SizeFrame {
                height: None,
                moving: false,
                settled: false,
            };
        };
        let spring = self.spring.get_or_insert_with(|| Spring::new(target));
        let retargeted = (spring.target() - target).abs() > SIZE_EPSILON;
        if retargeted {
            spring.retarget(target);
        }
        let dt = self
            .last_step
            .map_or(Duration::ZERO, |last| now.saturating_duration_since(last));
        self.last_step = Some(now);

        let stale = self.moving && dt > STALE_AFTER;
        let snap = reduce_motion || !animate || stale || std::mem::take(&mut self.snap_next);
        let settled = if snap || profile.spring_response_ms() <= 0. {
            spring.snap(None);
            true
        } else if spring.settled() {
            true
        } else {
            // From rest, the time since the last render says nothing about
            // frame pacing (a row may sit idle for seconds), so the first step
            // covers one nominal frame, as the web's spring driver does.
            let dt_ms = if self.moving {
                dt.as_secs_f32() * 1000.
            } else {
                FIRST_STEP_MS
            };
            spring.step_profile(dt_ms, profile)
        };
        let was_moving = self.moving;
        self.moving = !settled;
        SizeFrame {
            height: Some(spring.value()),
            moving: self.moving,
            settled: settled && (was_moving || retargeted),
        }
    }
}

type SettledHandler = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct AnimatedSize {
    id: ElementId,
    collapsed: bool,
    profile: MotionProfile,
    animate: bool,
    on_settled: Option<SettledHandler>,
    outer: Div,
    content: Div,
}

impl AnimatedSize {
    /// `id` keys the state; derive it from the row's identity, never from a
    /// list index.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            collapsed: false,
            profile: MotionProfile::Standard,
            animate: true,
            on_settled: None,
            outer: div().flex_shrink_0(),
            content: div(),
        }
    }

    /// Animate to zero height. The content stays laid out (but clipped), so
    /// expanding again knows its natural height.
    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }

    pub fn profile(mut self, profile: MotionProfile) -> Self {
        self.profile = profile;
        self
    }

    /// Whether a change in height plays (default). False snaps to the target
    /// and reports settled: for changes the user cannot see.
    pub fn animate(mut self, animate: bool) -> Self {
        self.animate = animate;
        self
    }

    /// Called (deferred, so it may touch a `ListState`) when the height comes
    /// to rest after moving.
    pub fn on_settled(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_settled = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for AnimatedSize {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.content.extend(elements);
    }
}

impl Styled for AnimatedSize {
    fn style(&mut self) -> &mut StyleRefinement {
        self.outer.style()
    }
}

impl RenderOnce for AnimatedSize {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id, cx, |_, _| SizeState::default());
        let now = cx.background_executor().now();
        let reduce_motion = cx.reduce_motion();
        let frame = state.update(cx, |state, _| {
            state.advance(
                now,
                self.collapsed,
                self.profile,
                self.animate,
                reduce_motion,
            )
        });
        if frame.moving {
            window.request_animation_frame();
        }
        if frame.settled
            && let Some(handler) = self.on_settled
        {
            window.defer(cx, move |window, cx| handler(window, cx));
        }
        self.outer
            .overflow_hidden()
            .when_some(frame.height, |el, height| el.h(px(height)))
            .on_children_prepainted(move |bounds, window, cx| {
                let Some(content) = bounds.first() else {
                    return;
                };
                let (height, width) = (
                    f32::from(content.size.height),
                    f32::from(content.size.width),
                );
                if state.update(cx, |state, _| state.observe(height, width)) {
                    window.request_animation_frame();
                }
            })
            .child(self.content)
    }
}

#[cfg(test)]
#[path = "tests/size.rs"]
mod tests;
