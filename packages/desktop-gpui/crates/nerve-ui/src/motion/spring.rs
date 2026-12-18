//! Critically damped spring over a scalar (`height-spring.ts`).

use super::tokens::MotionProfile;

/// (1 + x)e^-x = 0.01 at x ≈ 6.64: the spring is 99% there at its response.
const RESPONSE_OMEGA_FACTOR: f32 = 6.64;
const SETTLE_DISTANCE: f32 = 0.5;
const SETTLE_VELOCITY: f32 = 5.;
/// Most time one frame may advance a spring. A stalled frame then continues
/// the motion instead of covering most of it in a single jump.
pub const MAX_STEP_MS: f32 = 24.;

/// Retargeting keeps position and velocity, so steps arriving close together
/// blend into one continuous motion, and critical damping never overshoots.
/// Pure and clock-free: callers pass frame deltas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    value: f32,
    velocity: f32,
    goal: f32,
}

impl Spring {
    pub const fn new(value: f32) -> Self {
        Self {
            value,
            velocity: 0.,
            goal: value,
        }
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn target(&self) -> f32 {
        self.goal
    }

    pub fn velocity(&self) -> f32 {
        self.velocity
    }

    pub fn settled(&self) -> bool {
        self.value == self.goal && self.velocity == 0.
    }

    pub fn retarget(&mut self, target: f32) {
        self.goal = target;
    }

    /// Jump to `target` (the current goal when `None`) and stop.
    pub fn snap(&mut self, target: Option<f32>) {
        self.goal = target.unwrap_or(self.goal);
        self.value = self.goal;
        self.velocity = 0.;
    }

    /// Advance one frame; true once settled at the target.
    pub fn step(&mut self, dt_ms: f32, response_ms: f32) -> bool {
        if self.settled() {
            return true;
        }
        if response_ms <= 0. {
            self.snap(None);
            return true;
        }
        // The exact critically damped solution over dt: frame-rate
        // independent and unconditionally stable.
        let t = dt_ms.clamp(0., MAX_STEP_MS) / 1000.;
        let omega = RESPONSE_OMEGA_FACTOR / (response_ms / 1000.);
        let offset = self.value - self.goal;
        let coefficient = self.velocity + omega * offset;
        let decay = (-omega * t).exp();
        self.value = self.goal + (offset + coefficient * t) * decay;
        self.velocity = (self.velocity - omega * coefficient * t) * decay;
        if (self.goal - self.value).abs() < SETTLE_DISTANCE && self.velocity.abs() < SETTLE_VELOCITY
        {
            self.snap(None);
            return true;
        }
        false
    }

    /// `step` with the response of a motion profile.
    pub fn step_profile(&mut self, dt_ms: f32, profile: MotionProfile) -> bool {
        self.step(dt_ms, profile.spring_response_ms())
    }
}

#[cfg(test)]
#[path = "tests/spring.rs"]
mod tests;
