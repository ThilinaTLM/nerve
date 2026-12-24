use super::*;
use crate::motion::tokens::EASE_OUT;

const D: Duration = Duration::from_millis(300);

fn t(base: Instant, ms: u64) -> Instant {
    base + Duration::from_millis(ms)
}

#[test]
fn starts_at_rest_without_a_transition() {
    let base = Instant::now();
    let mut tween = Tween::at(1.);
    let frame = tween.frame(base, 1., D, EASE_OUT, false);
    assert_eq!(
        (frame.value, frame.animating, frame.settled),
        (1., false, false)
    );
}

#[test]
fn eases_to_a_new_target_and_settles_once() {
    let base = Instant::now();
    let mut tween = Tween::at(0.);
    let start = tween.frame(base, 1., D, EASE_OUT, false);
    assert_eq!((start.value, start.animating), (0., true));
    let mid = tween.frame(t(base, 150), 1., D, EASE_OUT, false);
    // Ease-out is past halfway at half the time.
    assert!(mid.value > 0.5 && mid.value < 1., "{mid:?}");
    let end = tween.frame(t(base, 300), 1., D, EASE_OUT, false);
    assert_eq!((end.value, end.animating, end.settled), (1., false, true));
    let after = tween.frame(t(base, 320), 1., D, EASE_OUT, false);
    assert!(!after.settled && !after.animating);
}

#[test]
fn a_retarget_mid_way_continues_from_the_current_value() {
    let base = Instant::now();
    let mut tween = Tween::at(0.);
    tween.frame(base, 1., D, EASE_OUT, false);
    let mid = tween.frame(t(base, 100), 1., D, EASE_OUT, false).value;
    let back = tween.frame(t(base, 100), 0., D, EASE_OUT, false);
    assert!(
        (back.value - mid).abs() < 1e-6,
        "no jump: {mid} vs {back:?}"
    );
    let later = tween.frame(t(base, 250), 0., D, EASE_OUT, false);
    assert!(later.value < mid);
    let end = tween.frame(t(base, 400), 0., D, EASE_OUT, false);
    assert_eq!((end.value, end.settled), (0., true));
}

#[test]
fn reduced_motion_jumps() {
    let base = Instant::now();
    let mut tween = Tween::at(0.);
    let frame = tween.frame(base, 1., D, EASE_OUT, true);
    assert_eq!(
        (frame.value, frame.animating, frame.settled),
        (1., false, true)
    );
}
