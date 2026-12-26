use super::*;

const MS: fn(u64) -> Duration = Duration::from_millis;

#[test]
fn resumes_within_32px_or_while_following() {
    assert!(at_end(true, 5000.));
    assert!(at_end(false, 32.));
    assert!(!at_end(false, 33.));
}

#[test]
fn scroll_keys_and_which_stop_following() {
    assert_eq!(ScrollKey::parse("up", false), Some(ScrollKey::Up));
    assert_eq!(ScrollKey::parse("space", false), Some(ScrollKey::PageDown));
    assert_eq!(ScrollKey::parse("space", true), Some(ScrollKey::PageUp));
    assert_eq!(ScrollKey::parse("a", false), None);
    for key in [ScrollKey::Up, ScrollKey::PageUp, ScrollKey::Home] {
        assert!(key.away_from_end());
    }
    for key in [ScrollKey::Down, ScrollKey::PageDown, ScrollKey::End] {
        assert!(!key.away_from_end());
    }
}

#[test]
fn near_jumps_animate_the_whole_distance() {
    assert_eq!(
        plan_jump(2400., 800.),
        JumpPlan {
            skip: 0.,
            animate: 2400.
        }
    );
}

#[test]
fn far_jumps_land_a_viewport_above_the_end_then_animate() {
    assert_eq!(
        plan_jump(10_000., 800.),
        JumpPlan {
            skip: 9200.,
            animate: 800.
        }
    );
}

#[test]
fn jump_closes_in_on_a_moving_end() {
    assert_eq!(jump_scroll_top(1000., 500., 0.), 500.);
    assert_eq!(jump_scroll_top(1000., 500., 1.), 1000.);
    // The end grew by 100 mid-way: the target follows it.
    assert_eq!(jump_scroll_top(1100., 500., 0.5), 850.);
}

#[test]
fn latest_waits_120ms_away_from_the_end() {
    let t0 = Instant::now();
    let mut tracker = LatestTracker::default();
    assert_eq!(
        tracker.update(t0, true),
        LatestState {
            shown: false,
            wake_in: Some(MS(120))
        }
    );
    assert_eq!(
        tracker.update(t0 + MS(50), true),
        LatestState {
            shown: false,
            wake_in: Some(MS(70))
        }
    );
    assert!(tracker.update(t0 + MS(120), true).shown);
}

#[test]
fn returning_to_the_end_resets_the_delay() {
    let t0 = Instant::now();
    let mut tracker = LatestTracker::default();
    tracker.update(t0, true);
    assert!(!tracker.update(t0 + MS(500), false).shown);
    // A short flash away restarts the wait.
    assert!(!tracker.update(t0 + MS(600), true).shown);
}

#[test]
fn edge_fades_take_150ms_and_reduced_motion_jumps() {
    let t0 = Instant::now();
    let mut fades = EdgeFades::default();
    assert_eq!(fades.update(t0, true, false, false), (0., 0., true));
    let (top, bottom, animating) = fades.update(t0 + MS(75), true, false, false);
    assert!((top - 0.5).abs() < 1e-6 && bottom == 0. && animating);
    assert_eq!(
        fades.update(t0 + MS(150), true, false, false),
        (1., 0., false)
    );
    assert_eq!(
        fades.update(t0 + MS(160), false, true, true),
        (0., 1., false)
    );
}

#[test]
fn only_a_scroll_towards_the_end_resumes_following() {
    // A touch step away from the end stays away.
    assert!(!resumes(22., 0.));
    assert!(!resumes(30., 22.));
    assert!(resumes(12., 30.));
    assert!(!resumes(40., 90.));
}
