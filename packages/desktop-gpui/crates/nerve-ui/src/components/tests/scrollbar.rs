use super::*;

const MS: fn(u64) -> Duration = Duration::from_millis;

#[test]
fn thumb_is_proportional_to_the_viewport() {
    // 400 viewport over 1600 content: a quarter of the track.
    let thumb = thumb_geometry(400.0, 400.0, 1200.0, 0.0, MIN_THUMB).unwrap();
    assert_eq!(
        thumb,
        Thumb {
            start: 0.0,
            len: 100.0
        }
    );
}

#[test]
fn thumb_keeps_a_minimum_length_and_ends_at_the_track_end() {
    let thumb = thumb_geometry(400.0, 400.0, 99_600.0, 99_600.0, MIN_THUMB).unwrap();
    assert_eq!(thumb.len, MIN_THUMB);
    assert_eq!(thumb.start + thumb.len, 400.0);
}

#[test]
fn minimum_never_exceeds_the_track() {
    let thumb = thumb_geometry(30.0, 30.0, 1000.0, 0.0, MIN_THUMB).unwrap();
    assert_eq!(thumb.len, 30.0);
}

#[test]
fn no_thumb_when_nothing_scrolls() {
    assert_eq!(thumb_geometry(400.0, 400.0, 0.0, 0.0, MIN_THUMB), None);
    assert_eq!(thumb_geometry(0.0, 400.0, 100.0, 0.0, MIN_THUMB), None);
}

#[test]
fn offset_and_thumb_start_map_both_ways() {
    let (track, viewport, max) = (400.0, 400.0, 1200.0);
    for offset in [0.0, 300.0, 777.0, 1200.0] {
        let thumb = thumb_geometry(track, viewport, max, offset, MIN_THUMB).unwrap();
        let back = offset_for_thumb_start(thumb.start, thumb.len, track, max);
        assert!((back - offset).abs() < 0.01, "{offset} -> {back}");
    }
    assert_eq!(offset_for_thumb_start(-50.0, 100.0, 400.0, 1200.0), 0.0);
    assert_eq!(offset_for_thumb_start(900.0, 100.0, 400.0, 1200.0), 1200.0);
}

#[test]
fn track_click_pages_toward_the_click() {
    let thumb = Thumb {
        start: 100.0,
        len: 100.0,
    };
    assert_eq!(page_offset(500.0, 400.0, 1200.0, 300.0, thumb), 900.0);
    assert_eq!(page_offset(500.0, 400.0, 1200.0, 20.0, thumb), 100.0);
    assert_eq!(page_offset(100.0, 400.0, 1200.0, 20.0, thumb), 0.0);
    assert_eq!(page_offset(1000.0, 400.0, 1200.0, 390.0, thumb), 1200.0);
}

#[test]
fn reach_zones() {
    assert_eq!(
        reach(4.0, true),
        Reach {
            near_edge: true,
            in_lane: true
        }
    );
    assert_eq!(
        reach(12.0, true),
        Reach {
            near_edge: true,
            in_lane: false
        }
    );
    assert_eq!(reach(40.0, true), Reach::default());
    assert_eq!(reach(4.0, false), Reach::default());
    assert_eq!(reach(-1.0, true), Reach::default());
}

#[test]
fn visible_while_held_or_lingering_only() {
    assert!(!wants_visible(None, false));
    assert!(wants_visible(Some(MS(999)), false));
    assert!(!wants_visible(Some(MS(1000)), false));
    assert!(wants_visible(Some(MS(5000)), true));
}

#[test]
fn fades_in_over_80ms_and_out_over_200ms() {
    assert_eq!(step_opacity(0.0, true, MS(80), false), 1.0);
    assert!((step_opacity(0.0, true, MS(40), false) - 0.5).abs() < 1e-6);
    assert_eq!(step_opacity(1.0, false, MS(200), false), 0.0);
    assert!((step_opacity(1.0, false, MS(100), false) - 0.5).abs() < 1e-6);
}

#[test]
fn reduced_motion_jumps() {
    assert_eq!(step_opacity(0.0, true, MS(1), true), 1.0);
    assert_eq!(step_opacity(1.0, false, MS(1), true), 0.0);
}

#[test]
fn frames_only_while_fading() {
    assert!(!needs_frame(0.0, false));
    assert!(!needs_frame(1.0, true));
    assert!(needs_frame(0.0, true));
    assert!(needs_frame(0.4, true));
    assert!(needs_frame(0.4, false));
    assert!(needs_frame(1.0, false));
}

#[test]
fn linger_wake_up_is_the_time_left() {
    assert_eq!(linger_remaining(MS(300)), Some(MS(700)));
    assert_eq!(linger_remaining(MS(1000)), None);
    assert_eq!(linger_remaining(MS(2000)), None);
}
