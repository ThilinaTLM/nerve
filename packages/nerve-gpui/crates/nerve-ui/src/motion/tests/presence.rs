use super::*;
use crate::motion::tokens::ENTER_RISE_PX;

fn t(base: Instant, ms: u64) -> Instant {
    base + Duration::from_millis(ms)
}

const STANDARD: MotionProfile = MotionProfile::Standard;

#[test]
fn enters_with_opacity_and_a_four_pixel_rise() {
    let base = Instant::now();
    let mut state = PresenceState::default();
    let start = state.frame(base, true, true, STANDARD, Duration::ZERO, false);
    assert_eq!(
        (start.opacity, start.rise, start.animating),
        (0., ENTER_RISE_PX, true)
    );
    let mid = state.frame(t(base, 90), true, true, STANDARD, Duration::ZERO, false);
    assert!(mid.opacity > 0.5 && mid.opacity < 1.);
    assert!(mid.rise > 0. && mid.rise < 1.5);
    let end = state.frame(t(base, 180), true, true, STANDARD, Duration::ZERO, false);
    assert_eq!((end.opacity, end.rise, end.animating), (1., 0., false));
}

#[test]
fn denser_bursts_rise_less() {
    let base = Instant::now();
    let rise = |profile| {
        let mut state = PresenceState::default();
        state
            .frame(base, true, true, profile, Duration::ZERO, false)
            .rise
    };
    assert_eq!(rise(MotionProfile::Compact), ENTER_RISE_PX / 2.);
    assert_eq!(rise(MotionProfile::Minimal), 0.);
}

#[test]
fn an_entrance_waits_for_its_delay() {
    let base = Instant::now();
    let mut state = PresenceState::default();
    let delay = Duration::from_millis(48);
    state.frame(base, true, true, MotionProfile::Compact, delay, false);
    let waiting = state.frame(
        t(base, 40),
        true,
        true,
        MotionProfile::Compact,
        delay,
        false,
    );
    assert_eq!((waiting.opacity, waiting.animating), (0., true));
    let done = state.frame(
        t(base, 48 + 120),
        true,
        true,
        MotionProfile::Compact,
        delay,
        false,
    );
    assert_eq!(done.opacity, 1.);
}

#[test]
fn rows_that_do_not_enter_start_at_rest() {
    let base = Instant::now();
    let mut state = PresenceState::default();
    let frame = state.frame(base, true, false, STANDARD, Duration::ZERO, false);
    assert_eq!(
        (frame.opacity, frame.rise, frame.animating),
        (1., 0., false)
    );
}

#[test]
fn reduced_motion_shows_immediately_and_exits_immediately() {
    let base = Instant::now();
    let mut state = PresenceState::default();
    let shown = state.frame(base, true, true, STANDARD, Duration::ZERO, true);
    assert_eq!((shown.opacity, shown.animating), (1., false));
    let gone = state.frame(t(base, 1), false, true, STANDARD, Duration::ZERO, true);
    assert!(gone.faded_out && gone.just_exited && gone.opacity == 0.);
}

#[test]
fn exit_fades_out_and_reports_once() {
    let base = Instant::now();
    let mut state = PresenceState::default();
    state.frame(base, true, false, STANDARD, Duration::ZERO, false);
    let start = state.frame(t(base, 1000), false, false, STANDARD, Duration::ZERO, false);
    assert!(start.opacity > 0.99 && !start.faded_out && start.animating);
    let mid = state.frame(t(base, 1060), false, false, STANDARD, Duration::ZERO, false);
    assert!(mid.opacity > 0. && mid.opacity < 1.);
    let end = state.frame(t(base, 1120), false, false, STANDARD, Duration::ZERO, false);
    assert!(end.faded_out && end.just_exited && end.opacity == 0.);
    let after = state.frame(t(base, 1200), false, false, STANDARD, Duration::ZERO, false);
    assert!(after.faded_out && !after.just_exited);
}

#[test]
fn returning_cancels_the_exit() {
    let base = Instant::now();
    let mut state = PresenceState::default();
    state.frame(base, true, false, STANDARD, Duration::ZERO, false);
    state.frame(t(base, 1000), false, false, STANDARD, Duration::ZERO, false);
    let back = state.frame(t(base, 1010), true, false, STANDARD, Duration::ZERO, false);
    assert_eq!((back.opacity, back.faded_out), (1., false));
}

#[test]
fn list_keeps_removed_items_in_place_until_finished() {
    let mut list = PresenceList::new();
    list.set(vec![("a", 1), ("b", 2), ("c", 3)]);
    list.set(vec![("a", 1), ("c", 3)]);
    let order: Vec<_> = list.iter().map(|(k, _, present)| (*k, present)).collect();
    assert_eq!(order, [("a", true), ("b", false), ("c", true)]);
    list.set(vec![("a", 1), ("c", 3), ("d", 4)]);
    assert_eq!(list.len(), 4);
    list.finish(&"b");
    let keys: Vec<_> = list.iter().map(|(k, ..)| *k).collect();
    assert_eq!(keys, ["a", "c", "d"]);
}

#[test]
fn list_finish_never_drops_a_live_item_and_revives_returning_items() {
    let mut list = PresenceList::new();
    list.set(vec![("a", 1), ("b", 2)]);
    list.finish(&"a");
    assert_eq!(list.len(), 2);
    list.set(vec![("b", 2)]);
    list.set(vec![("a", 1), ("b", 2)]);
    assert!(list.iter().all(|(_, _, present)| present));
    assert_eq!(list.len(), 2);
}

#[test]
fn list_places_a_removed_head_first() {
    let mut list = PresenceList::new();
    list.set(vec![("a", 1), ("b", 2)]);
    list.set(vec![("b", 2)]);
    let keys: Vec<_> = list.iter().map(|(k, ..)| *k).collect();
    assert_eq!(keys, ["a", "b"]);
}

#[test]
fn crossfade_swaps_over_180ms_and_holds_the_previous_key() {
    let base = Instant::now();
    let mut state = CrossfadeState::<&str>::default();
    let first = state.frame(base, &"queued", false);
    assert_eq!((first.incoming, first.animating), (1., false));
    assert_eq!(state.previous(), None);

    let swap = state.frame(t(base, 100), &"sent", false);
    assert_eq!((swap.incoming, swap.outgoing), (0., 1.));
    assert!(swap.animating);
    assert_eq!(state.previous(), Some(&"queued"));
    let mid = state.frame(t(base, 190), &"sent", false);
    assert!(mid.incoming > 0. && mid.incoming < 1.);
    assert!((mid.incoming + mid.outgoing - 1.).abs() < 1e-6);
    let end = state.frame(t(base, 280), &"sent", false);
    assert_eq!((end.incoming, end.animating), (1., false));
    assert_eq!(state.previous(), None);
}

#[test]
fn crossfade_swaps_instantly_under_reduced_motion() {
    let base = Instant::now();
    let mut state = CrossfadeState::<u8>::default();
    state.frame(base, &1, true);
    let swap = state.frame(t(base, 1), &2, true);
    assert_eq!((swap.incoming, swap.animating), (1., false));
    assert_eq!(state.previous(), None);
}
