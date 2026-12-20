use super::*;
use crate::diff_view::model::DiffModel;

#[test]
fn word_ranges_mark_the_changed_characters() {
    let (old, new) = word_ranges("let total = a + b;", "let total = a * b;");
    assert_eq!(old, vec![14..15]);
    assert_eq!(new, vec![14..15]);
}

#[test]
fn replaced_and_long_lines_get_no_word_diff() {
    assert_eq!(word_ranges("abcdef", "xyz123"), Default::default());
    let long = "x".repeat(MAX_WORD_CHARS);
    assert_eq!(word_ranges(&long, &format!("{long}y")), Default::default());
}

#[test]
fn pairs_the_nth_removed_with_the_nth_added() {
    let m = DiffModel::new(
        "keep\nfoo(1)\nbar(2)\n".into(),
        "keep\nfoo(7)\nbar(2)\nbaz\n".into(),
    )
    .unwrap();
    // lines: keep, -foo(1), +foo(7), bar(2), +baz
    assert_eq!(
        m.words.get(&1),
        Some(&std::iter::once(4..5).collect::<Vec<_>>())
    );
    assert_eq!(
        m.words.get(&2),
        Some(&std::iter::once(4..5).collect::<Vec<_>>())
    );
    assert!(!m.words.contains_key(&4));
}

#[test]
fn background_splits_runs_at_range_edges() {
    let run = |len| TextRun {
        len,
        font: gpui::Font::default(),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let bg = Hsla {
        h: 0.5,
        s: 1.,
        l: 0.5,
        a: 1.,
    };
    let out = with_background(vec![run(4), run(6)], &[2..6, 9..10], bg);
    let shape: Vec<_> = out
        .iter()
        .map(|r| (r.len, r.background_color.is_some()))
        .collect();
    assert_eq!(
        shape,
        vec![(2, false), (2, true), (2, true), (3, false), (1, true)]
    );
}

#[test]
fn find_ranges_ignore_ascii_case() {
    assert_eq!(find_ranges("Foo foo FOO", "foo"), vec![0..3, 4..7, 8..11]);
    assert!(find_ranges("abc", "").is_empty());
}
