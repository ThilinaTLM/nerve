//! `Tween`: a value that eases between two states over a fixed duration,
//! as a CSS transition does (`transition: height 300ms ease-out`) or a
//! Svelte `transition:` that plays in and out. Pure and clock-free: the
//! owner passes `now` every frame and requests the next one while
//! `animating`. A change of target mid-way starts a new transition from the
//! current value, as CSS retargets, so toggling never jumps.

use std::time::Duration;
use web_time::Instant;

use super::easing::CubicBezier;

/// A tween's state; `Default` starts at rest at 0.
#[derive(Clone, Debug, Default)]
pub struct Tween {
    from: f32,
    to: f32,
    started: Option<Instant>,
    /// Reported `settled` for the transition that just ended.
    settled_reported: bool,
}

/// What a frame renders.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TweenFrame {
    /// The eased value, between the two targets.
    pub value: f32,
    /// A further frame is needed.
    pub animating: bool,
    /// The transition came to rest on this frame.
    pub settled: bool,
}

impl Tween {
    /// At rest at `value`: the first render shows it without a transition,
    /// as CSS does not transition an element's initial style.
    pub fn at(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            started: None,
            settled_reported: true,
        }
    }

    /// The target the tween is heading for (or resting at).
    pub fn target(&self) -> f32 {
        self.to
    }

    /// Advances to `now` heading for `target`. Reduced motion (or a zero
    /// duration) jumps to the target.
    pub fn frame(
        &mut self,
        now: Instant,
        target: f32,
        duration: Duration,
        easing: CubicBezier,
        reduce_motion: bool,
    ) -> TweenFrame {
        if target != self.to {
            let current = self.value_at(now, duration, easing);
            self.from = current;
            self.to = target;
            self.started = Some(now);
            self.settled_reported = false;
        }
        if reduce_motion || duration.is_zero() {
            self.from = self.to;
            self.started = None;
        }
        let value = self.value_at(now, duration, easing);
        let done = self.progress(now, duration) >= 1.;
        if done {
            self.from = self.to;
            self.started = None;
        }
        let settled = done && !self.settled_reported;
        self.settled_reported |= done;
        TweenFrame {
            value,
            animating: !done,
            settled,
        }
    }

    fn progress(&self, now: Instant, duration: Duration) -> f32 {
        match self.started {
            Some(at) if !duration.is_zero() => (now.saturating_duration_since(at).as_secs_f32()
                / duration.as_secs_f32())
            .clamp(0., 1.),
            _ => 1.,
        }
    }

    fn value_at(&self, now: Instant, duration: Duration, easing: CubicBezier) -> f32 {
        let eased = easing.ease(self.progress(now, duration));
        self.from + (self.to - self.from) * eased
    }
}

#[cfg(test)]
#[path = "tests/tween.rs"]
mod tests;
