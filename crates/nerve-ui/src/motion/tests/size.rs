use super::*;

fn ms(base: Instant, value: u64) -> Instant {
    base + Duration::from_millis(value)
}

const PROFILE: MotionProfile = MotionProfile::Standard;

/// Frames at 60 Hz until the state rests; returns (heights, frames).
fn run(state: &mut SizeState, start: Instant, collapsed: bool) -> Vec<f32> {
    let mut heights = Vec::new();
    for frame in 0..200 {
        let now = start + Duration::from_micros(16_667 * frame);
        let out = state.advance(now, collapsed, PROFILE, true, false);
        heights.push(out.height.unwrap());
        if !out.moving {
            break;
        }
    }
    heights
}

#[test]
fn is_auto_until_measured_and_then_starts_at_rest() {
    let base = Instant::now();
    let mut state = SizeState::default();
    assert_eq!(
        state.advance(base, false, PROFILE, true, false).height,
        None
    );
    assert!(state.observe(80., 300.));
    let frame = state.advance(base, false, PROFILE, true, false);
    assert_eq!(frame.height, Some(80.));
    assert!(
        !frame.moving && !frame.settled,
        "first measurement must not animate"
    );
}

#[test]
fn a_collapsed_row_is_zero_high_before_it_is_measured() {
    let base = Instant::now();
    let mut state = SizeState::default();
    assert_eq!(
        state.advance(base, true, PROFILE, true, false).height,
        Some(0.)
    );
}

#[test]
fn grows_smoothly_and_reports_settled_once() {
    let base = Instant::now();
    let mut state = SizeState::default();
    state.observe(40., 300.);
    state.advance(base, false, PROFILE, true, false);
    state.observe(160., 300.);
    let first = state.advance(ms(base, 16), false, PROFILE, true, false);
    assert!(first.moving && !first.settled);

    let mut heights = vec![first.height.unwrap()];
    let mut settled = 0;
    for frame in 2..60 {
        let out = state.advance(ms(base, 16 * frame), false, PROFILE, true, false);
        heights.push(out.height.unwrap());
        settled += usize::from(out.settled);
        if !out.moving {
            break;
        }
    }
    assert_eq!(settled, 1);
    assert_eq!(*heights.last().unwrap(), 160.);
    assert!(
        heights.windows(2).all(|pair| pair[1] >= pair[0]),
        "monotonic, no overshoot"
    );
    assert!(heights.iter().all(|h| *h <= 160.));
    // ~280 ms at 60 Hz.
    assert!(
        (10..=24).contains(&heights.len()),
        "{} frames",
        heights.len()
    );
}

#[test]
fn collapsing_springs_to_zero_and_back() {
    let base = Instant::now();
    let mut state = SizeState::default();
    state.observe(100., 300.);
    state.advance(base, false, PROFILE, true, false);
    let down = run(&mut state, ms(base, 20), true);
    assert_eq!(*down.last().unwrap(), 0.);
    let up = run(&mut state, ms(base, 2000), false);
    assert_eq!(*up.last().unwrap(), 100.);
}

#[test]
fn retargeting_mid_flight_keeps_moving_without_a_jump() {
    let base = Instant::now();
    let mut state = SizeState::default();
    state.observe(0., 300.);
    state.advance(base, false, PROFILE, true, false);
    state.observe(100., 300.);
    let mut last = 0.;
    for frame in 1..=6 {
        last = state
            .advance(ms(base, 16 * frame), false, PROFILE, true, false)
            .height
            .unwrap();
    }
    state.observe(200., 300.);
    let next = state
        .advance(ms(base, 16 * 7), false, PROFILE, true, false)
        .height
        .unwrap();
    assert!(next > last && next - last < 40., "{last} -> {next}");
}

#[test]
fn reduced_motion_snaps_and_reports_settled() {
    let base = Instant::now();
    let mut state = SizeState::default();
    state.observe(40., 300.);
    state.advance(base, false, PROFILE, true, true);
    state.observe(160., 300.);
    let out = state.advance(ms(base, 16), false, PROFILE, true, true);
    assert_eq!(
        out,
        SizeFrame {
            height: Some(160.),
            moving: false,
            settled: true
        }
    );
}

#[test]
fn a_width_change_snaps_instead_of_animating() {
    let base = Instant::now();
    let mut state = SizeState::default();
    state.observe(40., 300.);
    state.advance(base, false, PROFILE, true, false);
    // Narrower: the text reflows taller.
    state.observe(80., 200.);
    let out = state.advance(ms(base, 16), false, PROFILE, true, false);
    assert_eq!((out.height, out.moving), (Some(80.), false));
}

#[test]
fn a_row_not_rendered_mid_motion_snaps_when_it_returns() {
    let base = Instant::now();
    let mut state = SizeState::default();
    state.observe(40., 300.);
    state.advance(base, false, PROFILE, true, false);
    state.observe(400., 300.);
    assert!(
        state
            .advance(ms(base, 16), false, PROFILE, true, false)
            .moving
    );
    // Scrolled off for a second, then back on screen.
    let out = state.advance(ms(base, 1016), false, PROFILE, true, false);
    assert_eq!(
        out,
        SizeFrame {
            height: Some(400.),
            moving: false,
            settled: true
        }
    );
}

#[test]
fn motion_from_rest_starts_with_one_nominal_frame() {
    let first_step = |idle_ms| {
        let base = Instant::now();
        let mut state = SizeState::default();
        state.observe(0., 300.);
        state.advance(base, false, PROFILE, true, false);
        state.observe(100., 300.);
        state
            .advance(ms(base, idle_ms), false, PROFILE, true, false)
            .height
            .unwrap()
    };
    // Rendered again at once, or after seconds idle: the same first step.
    assert_eq!(first_step(0), first_step(5_000));
    assert!(first_step(0) > 0.);
}

#[test]
fn an_idle_row_resumes_with_a_capped_step_not_a_snap() {
    let base = Instant::now();
    let mut state = SizeState::default();
    state.observe(40., 300.);
    state.advance(base, false, PROFILE, true, false);
    // Idle for ten seconds (settled), then the content grows.
    state.observe(400., 300.);
    let out = state.advance(ms(base, 10_000), false, PROFILE, true, false);
    assert!(out.moving);
    assert!(out.height.unwrap() < 100.);
}

#[test]
fn an_unseen_change_snaps_and_reports_settled() {
    let base = Instant::now();
    let mut state = SizeState::default();
    state.observe(40., 300.);
    state.advance(base, true, PROFILE, true, false);
    state.observe(40., 300.);
    let out = state.advance(ms(base, 16), false, PROFILE, false, false);
    assert_eq!(
        out,
        SizeFrame {
            height: Some(40.),
            moving: false,
            settled: true
        }
    );
}
