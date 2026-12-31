//! Lets a finger pull a list past its end: the list follows, less and less,
//! and springs back when the finger lifts. A fling that reaches the end
//! bounces. Mouse wheels and trackpads keep the plain stop.

use gpui::{
    AnyElement, App, DispatchPhase, ElementId, HitboxBehavior, InteractiveElement, IntoElement,
    ParentElement, RenderOnce, ScrollEvent, ScrollSource, Styled, TouchPhase, Window, canvas, div,
    px,
};
use web_time::Instant;

use super::scrollbar::ScrollableHandle;

/// The share of the finger's way that the list follows at first.
const FOLLOW: f32 = 0.55;
/// The spring's stiffness, per second. It never swings past the end.
const SPRING: f32 = 14.;
/// The fastest a fling hits the end, in pixels per second: it then goes about
/// 50 pixels too far.
const HARDEST: f32 = 2000.;
/// The time that one step of a fling stands for.
const FRAME: f32 = 1. / 60.;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Band {
    #[default]
    Rest,
    /// How far the finger has pulled.
    Held(f32),
    Back {
        from: f32,
        speed: f32,
        since: Instant,
    },
}

#[derive(Debug, Default)]
struct Pull {
    band: Band,
    /// A finger is scrolling, rather than the fling after it.
    finger: bool,
    /// The fling has bounced already.
    bounced: bool,
}

/// How far a list of `height` moves for a finger that pulled by `way`.
fn follow(way: f32, height: f32) -> f32 {
    let height = height.max(1.);
    way.signum() * (1. - 1. / (way.abs() * FOLLOW / height + 1.)) * height
}

/// The finger's way for a list that moved by `by`: [`follow`] reversed.
fn way(by: f32, height: f32) -> f32 {
    let height = height.max(1.);
    let part = (by.abs() / height).min(0.99);
    by.signum() * (1. / (1. - part) - 1.) * height / FOLLOW
}

impl Pull {
    /// How far the list is moved, and whether it is still moving by itself.
    fn at(&self, now: Instant, height: f32) -> (f32, bool) {
        match self.band {
            Band::Rest => (0., false),
            Band::Held(way) => (follow(way, height), false),
            Band::Back { from, speed, since } => {
                let t = now.saturating_duration_since(since).as_secs_f32();
                let by = (from + (speed + SPRING * from) * t) * (-SPRING * t).exp();
                let over = t > 0.1 && by.abs() < 0.3;
                (if over { 0. } else { by }, !over)
            }
        }
    }

    /// Takes a step of a scroll by `delta`; `top` and `bottom` say which ends
    /// the list is at. Returns whether the list itself must not scroll.
    fn scroll(
        &mut self,
        phase: TouchPhase,
        delta: f32,
        (top, bottom): (bool, bool),
        height: f32,
        now: Instant,
    ) -> bool {
        if phase == TouchPhase::Started {
            self.finger = true;
            self.bounced = false;
            // A finger catches the list on its way back.
            let (by, _) = self.at(now, height);
            self.band = if by == 0. {
                Band::Rest
            } else {
                Band::Held(way(by, height))
            };
        }
        let outward = (delta > 0. && top) || (delta < 0. && bottom);
        if matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            self.finger = false;
            let (from, _) = self.at(now, height);
            if let Band::Held(_) = self.band {
                self.band = Band::Back {
                    from,
                    speed: 0.,
                    since: now,
                };
                // What is left of the fling would only pull it out again.
                self.bounced = true;
                return true;
            }
            return false;
        }
        if !self.finger {
            if outward && !self.bounced {
                self.bounced = true;
                self.band = Band::Back {
                    from: 0.,
                    speed: (delta / FRAME).clamp(-HARDEST, HARDEST),
                    since: now,
                };
            }
            // The list is at its end: there is nothing to scroll.
            return outward;
        }
        match self.band {
            Band::Held(way) => {
                let next = way + delta;
                // Back over the end, the list scrolls again.
                self.band = if next == 0. || next.signum() != way.signum() {
                    Band::Rest
                } else {
                    Band::Held(next)
                };
                true
            }
            _ if outward => {
                self.band = Band::Held(delta);
                true
            }
            _ => false,
        }
    }
}

/// Wraps a list or page that scrolls by `handle` and fills its place.
#[derive(IntoElement)]
pub struct RubberBand<H: ScrollableHandle> {
    id: ElementId,
    handle: H,
    content: AnyElement,
}

impl<H: ScrollableHandle> RubberBand<H> {
    pub fn new(id: impl Into<ElementId>, handle: &H, content: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            handle: handle.clone(),
            content: content.into_any_element(),
        }
    }
}

impl<H: ScrollableHandle> RenderOnce for RubberBand<H> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| Pull::default());
        let handle = self.handle;
        let height = f32::from(handle.viewport().size.height);
        let now = cx.background_executor().now();
        let (by, moving) = state.read(cx).at(now, height);
        if moving {
            window.request_animation_frame();
        }
        div()
            .id(self.id)
            .relative()
            .size_full()
            .overflow_hidden()
            .child(
                canvas(
                    |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                    move |_, hitbox, window, _| {
                        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                            // Before the list: it would scroll back instead of
                            // giving in.
                            if phase != DispatchPhase::Capture
                                || event.source != ScrollSource::Touch
                                || !hitbox.should_handle_scroll(window)
                                || cx.reduce_motion()
                            {
                                return;
                            }
                            let delta = f32::from(event.delta.pixel_delta(px(20.)).y);
                            let (offset, most) = (handle.offset().y, handle.max_offset().y);
                            let ends = (offset >= px(-0.5), offset <= px(0.5) - most);
                            let now = cx.background_executor().now();
                            let consumed = state.update(cx, |pull, cx| {
                                let before = pull.band;
                                let consumed =
                                    pull.scroll(event.touch_phase, delta, ends, height, now);
                                if pull.band != before {
                                    cx.notify();
                                }
                                consumed
                            });
                            if consumed {
                                cx.stop_propagation();
                            }
                        });
                    },
                )
                .absolute()
                .inset_0(),
            )
            .child(div().relative().top(px(by)).size_full().child(self.content))
    }
}

#[cfg(test)]
#[path = "tests/rubber_band.rs"]
mod tests;
