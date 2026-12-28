use gpui::Keystroke;

use super::*;

#[test]
fn option_and_altgr_type_their_characters() {
    let held = |text: &'static str| Keystroke::parse(text).expect("keys").modifiers;
    assert!(types_text(held("alt-2"), Platform::Mac));
    assert!(types_text(held("ctrl-alt-q"), Platform::Windows));
    assert!(!types_text(held("alt-f"), Platform::Windows));
    assert!(!types_text(held("ctrl-a"), Platform::Windows));
    assert!(!types_text(held("cmd-a"), Platform::Mac));
    assert!(!types_text(held("alt-x"), Platform::Linux));
}
