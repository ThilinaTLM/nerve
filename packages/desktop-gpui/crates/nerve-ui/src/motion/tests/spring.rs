use super::*;

const FRAME_MS: f32 = 1000. / 60.;

#[test]
fn reaches_the_target_without_overshoot_within_the_response_time() {
    let mut spring = Spring::new(0.);
    spring.retarget(108.);
    let (mut max, mut frames, mut near) = (0_f32, 0, None);
    while !spring.step(FRAME_MS, 280.) {
        max = max.max(spring.value());
        frames += 1;
        if near.is_none() && 108. - spring.value() < 108. * 0.01 {
            near = Some(frames);
        }
        assert!(frames < 200, "never settled");
    }
    assert!(max <= 108., "overshoot to {max}");
    let near = near.unwrap_or(frames);
    assert!(
        near as f32 * FRAME_MS <= 280. * 1.1,
        "99% after {near} frames"
    );
    assert_eq!(spring.value(), 108.);
    assert!(spring.settled());
}

#[test]
fn keeps_velocity_when_retargeted_mid_flight() {
    let mut spring = Spring::new(0.);
    spring.retarget(18.);
    for _ in 0..5 {
        spring.step(FRAME_MS, 280.);
    }
    let before = spring.value();
    let velocity = spring.velocity();
    assert!(velocity > 0.);
    spring.retarget(36.);
    assert_eq!(
        spring.velocity(),
        velocity,
        "retarget must not reset velocity"
    );
    spring.step(FRAME_MS, 280.);
    let first = spring.value() - before;
    assert!(first > 0.);
    // No restart: the next frame continues smoothly instead of jumping.
    let mid = spring.value();
    spring.step(FRAME_MS, 280.);
    assert!((spring.value() - mid - first).abs() < 4.);
}

#[test]
fn never_covers_more_than_one_capped_step_on_a_stalled_frame() {
    let mut stalled = Spring::new(0.);
    stalled.retarget(150.);
    stalled.step(200., 120.);
    let mut capped = Spring::new(0.);
    capped.retarget(150.);
    capped.step(MAX_STEP_MS, 120.);
    assert_eq!(stalled.value(), capped.value());
    assert!(
        stalled.value() < 150. * 0.5,
        "jumped to {}",
        stalled.value()
    );
}

#[test]
fn snaps_when_the_response_is_zero() {
    let mut spring = Spring::new(10.);
    spring.retarget(50.);
    assert!(spring.step(FRAME_MS, 0.));
    assert_eq!(spring.value(), 50.);
}

#[test]
fn faster_profiles_settle_sooner() {
    let frames = |profile| {
        let mut spring = Spring::new(0.);
        spring.retarget(100.);
        let mut frames = 0;
        while !spring.step_profile(FRAME_MS, profile) {
            frames += 1;
        }
        frames
    };
    assert!(frames(MotionProfile::Minimal) < frames(MotionProfile::Compact));
    assert!(frames(MotionProfile::Compact) < frames(MotionProfile::Standard));
}
