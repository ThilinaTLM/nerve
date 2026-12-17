use super::*;

const FRAME_MS: f32 = 1000. / 60.;

fn run(pacer: &mut RevealPacer, ms: f32) -> usize {
    let mut shown = pacer.shown_len();
    let mut t = 0.;
    while t < ms {
        shown = pacer.advance(FRAME_MS);
        t += FRAME_MS;
    }
    shown
}

#[test]
fn starts_fully_revealed_so_remounts_never_replay_text() {
    let mut pacer = RevealPacer::new(120);
    assert_eq!(pacer.shown_len(), 120);
    assert!(pacer.settled());
    assert_eq!(pacer.advance(FRAME_MS), 120);
}

#[test]
fn reveals_a_trickle_at_the_minimum_rate() {
    let mut pacer = RevealPacer::new(0);
    pacer.set_target(5, false);
    let shown = run(&mut pacer, 50.);
    assert!((1..=((MIN_CPS * 50. / 1000.).ceil() as usize + 1)).contains(&shown));
    assert_eq!(run(&mut pacer, 1000.), 5);
    assert!(pacer.settled());
}

#[test]
fn catches_up_to_bursts_within_the_target_lag() {
    let mut pacer = RevealPacer::new(0);
    let mut target = 0;
    // 40-char bursts every 200 ms (~200 chars/s) with frames in between.
    for _ in 0..20 {
        target += 40;
        pacer.set_target(target, false);
        run(&mut pacer, 200.);
    }
    let lag = target - pacer.shown_len();
    assert!(
        lag as f32 <= 200. * TARGET_LAG_S,
        "lag {lag} chars exceeds the target lag"
    );
}

#[test]
fn snaps_very_old_backlog_in_instead_of_trailing_far_behind() {
    let mut pacer = RevealPacer::new(0);
    pacer.set_target(MAX_BACKLOG_CHARS * 3, false);
    assert_eq!(pacer.advance(0.), MAX_BACKLOG_CHARS * 2);
}

#[test]
fn flushes_the_remainder_quickly_once_the_source_is_done() {
    let mut pacer = RevealPacer::new(0);
    pacer.set_target(300, true);
    run(&mut pacer, DONE_FLUSH_S * 1000. + 2. * FRAME_MS);
    assert_eq!(pacer.shown_len(), 300);
}

#[test]
fn eases_into_a_burst_instead_of_jumping_to_the_catch_up_speed() {
    let mut pacer = RevealPacer::new(0);
    pacer.set_target(5, false);
    run(&mut pacer, 500.);
    pacer.set_target(400, false);
    let before = pacer.shown_len();
    let first = (pacer.advance(FRAME_MS) - before) as f32;
    // Unsmoothed, the first frame would reveal backlog / lag * frame (~26).
    let unsmoothed = (400. - before as f32) / TARGET_LAG_S * (FRAME_MS / 1000.);
    assert!(first < unsmoothed / 3., "first step {first} jumped");
    let mut steps = Vec::new();
    for _ in 0..20 {
        let start = pacer.shown_len();
        steps.push(pacer.advance(FRAME_MS) as i64 - start as i64);
    }
    for pair in steps.windows(2) {
        assert!(pair[1] - pair[0] <= 3, "speed jumped");
    }
}

#[test]
fn resets_the_eased_speed_on_snap() {
    let mut pacer = RevealPacer::new(0);
    pacer.set_target(1000, false);
    run(&mut pacer, 400.);
    assert!(pacer.current_rate() > MIN_CPS);
    pacer.snap();
    assert_eq!(pacer.current_rate(), MIN_CPS);
    assert!(pacer.settled());
}

#[test]
fn honours_a_shorter_target_lag() {
    let lagged = |lag: Option<f32>| {
        let mut pacer = RevealPacer::new(0);
        if let Some(lag) = lag {
            pacer = pacer.with_target_lag(lag);
        }
        let mut target = 0;
        for _ in 0..20 {
            target += 40;
            pacer.set_target(target, false);
            run(&mut pacer, 200.);
        }
        target - pacer.shown_len()
    };
    assert!(lagged(Some(0.12)) < lagged(None));
}

#[test]
fn follows_a_shrinking_target() {
    let mut pacer = RevealPacer::new(50);
    pacer.set_target(20, false);
    assert_eq!(pacer.shown_len(), 20);
    assert!(pacer.settled());
}

#[test]
fn reveal_never_splits_a_multibyte_character() {
    let text = "a😀é";
    assert_eq!(reveal_prefix(text, 0), "");
    assert_eq!(reveal_prefix(text, 1), "a");
    assert_eq!(reveal_prefix(text, 2), "a😀");
    assert_eq!(reveal_prefix(text, 9), text);
    // Byte lengths inside a character round up to its end, like the web's
    // surrogate-pair clamp.
    assert_eq!(reveal_boundary(text, 2), 5);
    assert_eq!(reveal_boundary(text, 1), 1);
    assert_eq!(reveal_boundary(text, 99), text.len());
}

#[test]
fn paces_by_characters_not_bytes() {
    // Four-byte characters reveal at the same character rate as ASCII.
    let text = "😀".repeat(20);
    let mut pacer = RevealPacer::new(0);
    pacer.set_target(text.chars().count(), false);
    let shown = run(&mut pacer, 500.);
    assert_eq!(shown, 20);
    assert_eq!(reveal_prefix(&text, shown), text);
}
