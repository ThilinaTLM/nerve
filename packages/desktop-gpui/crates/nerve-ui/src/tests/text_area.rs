use super::*;

#[test]
fn word_movement_skips_whitespace_and_punctuation_groups() {
    let text = "fn  main() {}";
    assert_eq!(next_word_end(text, 0), 2);
    assert_eq!(next_word_end(text, 2), 8);
    assert_eq!(next_word_end(text, 8), 10);
    assert_eq!(previous_word_start(text, 8), 4);
    assert_eq!(previous_word_start(text, 4), 0);
    assert_eq!(previous_word_start(text, 0), 0);
}

#[test]
fn lines_and_graphemes() {
    let text = "ab\ncé🙂\n";
    // Bytes: a b \n c é(2) 🙂(4) \n
    assert_eq!(line_start(text, 6), 3);
    assert_eq!(line_end(text, 3), 10);
    assert_eq!(next_grapheme(text, 4), 6);
    assert_eq!(next_grapheme(text, 6), 10);
    assert_eq!(previous_grapheme(text, 10), 6);
}

#[test]
fn utf16_round_trip() {
    let text = "e🙂漢";
    assert_eq!(offset_to_utf16(text, text.len()), 4);
    assert_eq!(range_from_utf16(text, &(1..3)), 1..5);
    assert_eq!(range_to_utf16(text, &(1..5)), 1..3);
}

#[test]
fn slices_runs_per_line() {
    let font = gpui::font("Outfit");
    let run = |len| TextRun {
        len,
        font: font.clone(),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let sliced = slice_runs(&[run(3), run(4), run(5)], 2..9);
    assert_eq!(
        sliced.iter().map(|r| r.len).collect::<Vec<_>>(),
        vec![1, 4, 2]
    );
}

#[test]
fn builds_runs_from_highlights_and_marked_text() {
    let base = TextRun {
        len: 0,
        font: gpui::font("Outfit"),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let red = HighlightStyle {
        color: Some(gpui::red()),
        ..Default::default()
    };
    let bg = HighlightStyle {
        background_color: Some(gpui::blue()),
        ..Default::default()
    };
    let text = "/cmd hi @file é";
    // Overlapping highlights, one invalid (splits é), one past the end.
    let runs = build_runs(
        text,
        &base,
        &[(0..4, red), (2..13, bg), (14..15, red), (10..99, red)],
        Some(&(5..7)),
    );
    let lens: Vec<_> = runs.iter().map(|r| r.len).collect();
    assert_eq!(lens, vec![2, 2, 1, 2, 6, 3]);
    assert_eq!(lens.iter().sum::<usize>(), text.len());
    assert_eq!(runs[0].color, gpui::red());
    assert_eq!(runs[1].background_color, Some(gpui::blue()));
    assert_eq!(runs[1].color, gpui::red());
    assert!(runs[3].underline.is_some());
    assert_eq!(runs[5].background_color, None);
    // Empty text keeps one empty run for shaping.
    assert_eq!(build_runs("", &base, &[], None).len(), 1);
}

#[test]
fn snaps_ranges_to_char_boundaries() {
    let text = "aé🙂";
    assert_eq!(snap_range(text, 2..4), 1..7);
    assert_eq!(snap_range(text, 5..99), 3..7);
    let (start, end) = (9, 3);
    assert_eq!(snap_range(text, start..end), 3..3);
}

#[test]
fn anchor_follows_edits_before_it() {
    // Typing before the anchor shifts it, typing at it leaves it before the
    // new text, and replacing across it collapses it to the edit's start.
    assert_eq!(map_anchor(10, &(2..2), 3), 13);
    assert_eq!(map_anchor(10, &(10..10), 3), 10);
    assert_eq!(map_anchor(10, &(12..12), 3), 10);
    assert_eq!(map_anchor(10, &(2..6), 1), 7);
    assert_eq!(map_anchor(10, &(8..12), 0), 8);
    assert_eq!(map_anchor(10, &(10..12), 0), 10);
    assert_eq!(map_anchor(10, &(4..10), 0), 4);
}

#[test]
fn anchor_clamps_to_a_char_boundary() {
    assert_eq!(clamp_to_boundary("aé", 2), 1);
    assert_eq!(clamp_to_boundary("ab", 9), 2);
}
