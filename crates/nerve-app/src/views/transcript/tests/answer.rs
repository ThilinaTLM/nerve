use super::*;

#[test]
fn a_request_waits_above_the_composer_while_the_user_types() {
    let mut shown = Shown::default();
    shown.arrive("a", true);
    assert!(!shown.replaces_composer("a"));
    // The keyboard closed.
    shown.arrive("a", false);
    assert!(shown.replaces_composer("a"));
    // Typing in the panel's own field changes nothing.
    shown.arrive("a", true);
    assert!(shown.replaces_composer("a"));
}

#[test]
fn the_next_request_opens_a_folded_panel() {
    let mut shown = Shown::default();
    shown.arrive("a", false);
    shown.folded = true;
    shown.arrive("a", false);
    assert!(shown.folded);
    shown.arrive("b", false);
    assert!(shown.replaces_composer("b") && !shown.folded);
}
