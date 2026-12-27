use super::*;

#[test]
fn only_lines_that_say_something_new_are_kept() {
    let kept = "Setting aside 2 failed items; continuing upgrade";
    assert_eq!(notice(&format!("{PREFIX}{kept}")), Some(kept));
    for repeated in [
        "Starting; steps pending: 0008-dictation-settings",
        "0008-dictation-settings: run \u{b7} 1 of 3",
        "Complete in 0.1s",
        "Failed: disk full; report: /home/x",
    ] {
        assert_eq!(notice(&format!("{PREFIX}{repeated}")), None);
    }
    assert_eq!(stray("(node:1) Warning: x"), Some("(node:1) Warning: x"));
    assert_eq!(stray(&format!("{PREFIX}{kept}")), None);
    assert_eq!(stray(""), None);
}
