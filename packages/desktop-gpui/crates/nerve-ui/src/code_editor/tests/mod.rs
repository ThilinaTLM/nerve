use super::*;

#[test]
fn dirty_tracks_the_saved_baseline() {
    let saved = Rope::from("fn main() {}\n");
    assert!(!is_dirty(&saved.clone(), &saved));
    assert!(is_dirty(&Rope::from("fn main() { }\n"), &saved));
    // Same length, different text.
    assert!(is_dirty(&Rope::from("fn main() {]\n"), &saved));
    // Editing back to the baseline is clean again.
    assert!(!is_dirty(&Rope::from("fn main() {}\n"), &saved));
}

#[test]
fn detects_indentation() {
    assert_eq!(
        detect_indent("fn a() {\n  b();\n    c();\n}\n"),
        Indent {
            hard_tabs: false,
            size: 2
        }
    );
    assert_eq!(
        detect_indent("fn a() {\n    b();\n}\n"),
        Indent {
            hard_tabs: false,
            size: 4
        }
    );
    assert!(detect_indent("a {\n\tb;\n}\n").hard_tabs);
}

#[test]
fn finds_words_and_occurrences() {
    let text = "let foo = foo_bar + foo;";
    assert_eq!(word_at(text, 5), Some(4..7));
    assert_eq!(word_at(text, 7), Some(4..7));
    assert_eq!(word_at(text, 3), Some(0..3));
    assert_eq!(occurrences(text, "foo"), vec![4..7, 10..13, 20..23]);
    assert!(occurrences(text, "").is_empty());
}
