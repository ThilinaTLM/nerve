use super::*;

#[test]
fn a_stale_timer_does_not_clear_a_newer_copy() {
    let mut state = CopyState::default();
    let first = state.start();
    let second = state.start();
    assert!(!state.finish(first));
    assert!(state.copied);
    assert!(state.finish(second));
    assert!(!state.copied);
}
