use super::*;
use crate::motion::tokens::{EASE_OUT, ENTER, SHIMMER_EASING};

fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 1e-4, "{a} != {b}");
}

#[test]
fn matches_known_css_curves() {
    // Values of the CSS `ease` and the named tokens at fixed progress.
    close(CubicBezier::new(0.25, 0.1, 0.25, 1.).ease(0.5), 0.802_403);
    close(ENTER.ease(0.5), 0.946_079);
    close(ENTER.ease(0.1), 0.396_693);
    close(EASE_OUT.ease(0.5), 0.684_643);
    close(SHIMMER_EASING.ease(0.25), 0.135_307);
}

#[test]
fn endpoints_are_exact_and_input_is_clamped() {
    for curve in [ENTER, EASE_OUT, SHIMMER_EASING] {
        assert_eq!(curve.ease(0.), 0.);
        assert_eq!(curve.ease(1.), 1.);
        assert_eq!(curve.ease(-3.), 0.);
        assert_eq!(curve.ease(7.), 1.);
    }
}

#[test]
fn linear_control_points_are_the_identity() {
    let curve = CubicBezier::new(0., 0., 1., 1.);
    for step in 0..=10 {
        let t = step as f32 / 10.;
        close(curve.ease(t), t);
    }
}

#[test]
fn is_monotonic_for_monotonic_curves() {
    let mut last = 0.;
    for step in 0..=200 {
        let value = ENTER.ease(step as f32 / 200.);
        assert!(value >= last - 1e-6);
        last = value;
    }
}
