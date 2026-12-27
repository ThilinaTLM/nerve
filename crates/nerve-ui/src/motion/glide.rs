//! Spreads scroll steps over a few frames.

use std::time::Duration;
use web_time::Instant;

/// Time constant of the approach: 95% of a step is done after three of these.
const TAU: Duration = Duration::from_millis(40);
/// What the first frame counts as, so that a step shows at once.
const FIRST_FRAME: Duration = Duration::from_millis(8);

/// A distance being scrolled: fast at first, then slowing down. Steps that
/// arrive meanwhile add up; one the other way drops what is left.
#[derive(Clone, Copy, Debug, Default)]
pub struct Glide {
    left: f32,
    last: Option<Instant>,
}

impl Glide {
    pub fn push(&mut self, distance: f32) {
        if self.left * distance < 0. {
            self.left = 0.;
        }
        self.left += distance;
    }

    /// How far to scroll in this frame. A rest below `epsilon` is done at once.
    pub fn step(&mut self, now: Instant, epsilon: f32) -> f32 {
        let dt = self
            .last
            .map_or(FIRST_FRAME, |last| now.saturating_duration_since(last));
        let mut step = self.left * (1. - (-dt.as_secs_f32() / TAU.as_secs_f32()).exp());
        if (self.left - step).abs() < epsilon {
            step = self.left;
        }
        self.left -= step;
        self.last = (self.left != 0.).then_some(now);
        step
    }

    pub fn active(&self) -> bool {
        self.left != 0.
    }
}

#[cfg(test)]
#[path = "tests/glide.rs"]
mod tests;
