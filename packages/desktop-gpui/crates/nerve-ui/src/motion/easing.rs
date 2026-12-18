//! CSS `cubic-bezier()` timing functions.

/// A cubic Bézier timing function through (0,0) and (1,1) with control
/// points (x1,y1) and (x2,y2), like CSS `cubic-bezier(x1, y1, x2, y2)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CubicBezier {
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
}

const NEWTON_ITERATIONS: usize = 8;
const NEWTON_EPSILON: f64 = 1e-6;

impl CubicBezier {
    pub const fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        Self { x1, y1, x2, y2 }
    }

    /// The eased value for progress `t` (clamped to 0..=1). The output may
    /// leave 0..=1 when a control point's y does.
    pub fn ease(&self, t: f32) -> f32 {
        let t = t.clamp(0., 1.);
        if t == 0. || t == 1. {
            return t;
        }
        let (x1, x2) = (self.x1 as f64, self.x2 as f64);
        let (y1, y2) = (self.y1 as f64, self.y2 as f64);
        let s = solve_for_x(t as f64, x1, x2);
        sample(s, y1, y2) as f32
    }

    /// As a closure, for `gpui::Animation::with_easing`.
    pub fn easing(self) -> impl Fn(f32) -> f32 + 'static {
        move |t| self.ease(t)
    }
}

/// One coordinate of the curve at parameter `s`.
fn sample(s: f64, p1: f64, p2: f64) -> f64 {
    let c = 3. * p1;
    let b = 3. * (p2 - p1) - c;
    let a = 1. - c - b;
    ((a * s + b) * s + c) * s
}

fn slope(s: f64, p1: f64, p2: f64) -> f64 {
    let c = 3. * p1;
    let b = 3. * (p2 - p1) - c;
    let a = 1. - c - b;
    (3. * a * s + 2. * b) * s + c
}

/// The curve parameter whose x equals `x`: Newton-Raphson, falling back to
/// bisection where the slope is flat.
fn solve_for_x(x: f64, x1: f64, x2: f64) -> f64 {
    let mut s = x;
    for _ in 0..NEWTON_ITERATIONS {
        let error = sample(s, x1, x2) - x;
        if error.abs() < NEWTON_EPSILON {
            return s;
        }
        let d = slope(s, x1, x2);
        if d.abs() < 1e-6 {
            break;
        }
        s -= error / d;
    }
    let (mut lo, mut hi) = (0., 1.);
    s = x;
    for _ in 0..40 {
        let error = sample(s, x1, x2) - x;
        if error.abs() < NEWTON_EPSILON {
            break;
        }
        if error > 0. {
            hi = s;
        } else {
            lo = s;
        }
        s = (lo + hi) / 2.;
    }
    s
}

pub fn linear(t: f32) -> f32 {
    t.clamp(0., 1.)
}

#[cfg(test)]
#[path = "tests/easing.rs"]
mod tests;
