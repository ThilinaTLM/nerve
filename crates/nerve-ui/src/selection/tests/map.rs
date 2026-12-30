use super::*;

/// `a **b&amp;c** d`: text "a b&c d"; the marks and the entity differ.
fn sample() -> SourceMap {
    let mut b = SourceMap::builder();
    b.push(2, 0..2); // "a "
    b.push(1, 4..5); // "b"
    b.push(1, 5..10); // "&" from "&amp;"
    b.push(1, 10..11); // "c"
    b.push(2, 13..15); // " d"
    b.finish()
}

#[test]
fn rendered_offsets_map_into_the_source() {
    let map = sample();
    assert_eq!(map.to_source(0), 0);
    assert_eq!(map.to_source(1), 1);
    // The start of "b" skips the `**`.
    assert_eq!(map.to_source(2), 4);
    // The atomic entity maps to its edges.
    assert_eq!(map.to_source(3), 5);
    assert_eq!(map.to_source(4), 10);
    assert_eq!(map.to_source(5), 13);
    assert_eq!(map.to_source(7), 15);
    assert_eq!(map.to_source(99), 15);
}

#[test]
fn source_offsets_snap_out_of_marks_by_bias() {
    let map = sample();
    // Inside the opening `**` (source 3): a start moves forward, an end back.
    assert_eq!(map.to_text(3, Bias::Start), 2);
    assert_eq!(map.to_text(3, Bias::End), 2);
    // Inside the closing `**` (source 11..13).
    assert_eq!(map.to_text(12, Bias::Start), 5);
    assert_eq!(map.to_text(12, Bias::End), 5);
    // Inside the entity: rounded outwards.
    assert_eq!(map.to_text(7, Bias::Start), 4);
    assert_eq!(map.to_text(7, Bias::End), 3);
    // Ends of the text.
    assert_eq!(map.to_text(0, Bias::Start), 0);
    assert_eq!(map.to_text(15, Bias::End), 7);
    assert_eq!(map.to_text(99, Bias::Start), 7);
}

#[test]
fn a_source_range_covers_the_text_between_its_marks() {
    let map = sample();
    assert_eq!(map.text_range(3..12), 2..5);
    assert_eq!(map.text_range(0..15), 0..7);
    // Only marks: nothing.
    assert!(map.text_range(11..13).is_empty());
}

#[test]
fn padding_splits_a_linear_run_and_sits_before_an_atomic_one() {
    let map = SourceMap::identity(6, 10).insert(3, 2);
    // "abc" + pad + "def": the pad has no source of its own.
    assert_eq!(map.to_source(0), 10);
    assert_eq!(map.to_source(2), 12);
    assert_eq!(map.to_source(5), 13);
    assert_eq!(map.to_source(7), 15);
    assert_eq!(map.text_range(10..16), 0..8);

    let atomic = SourceMap::from_runs(vec![Run {
        text: 0..1,
        source: 0..5,
    }]);
    let padded = atomic.insert(0, 2).insert(3, 2);
    assert_eq!(padded.text_range(0..5), 0..5);
}

#[test]
fn padding_at_the_end_follows_the_last_source() {
    let map = SourceMap::identity(3, 4).insert(3, 2);
    assert_eq!(map.to_source(5), 7);
    // The pad is part of a range that reaches the end of the source.
    assert_eq!(map.text_range(4..7), 0..5);
}

#[test]
fn truncating_drops_the_trailing_newline_of_a_code_block() {
    // "ab\ncd\n" from source 20..26, shown as "ab\ncd".
    let map = SourceMap::from_runs(vec![
        Run {
            text: 0..3,
            source: 20..23,
        },
        Run {
            text: 3..6,
            source: 23..26,
        },
    ])
    .truncated(5);
    assert_eq!(map.to_source(5), 25);
    assert_eq!(map.text_range(20..26), 0..5);
}

#[test]
fn extent_excludes_marks_around_the_text() {
    assert_eq!(sample().extent(), Some(0..15));
    let mut b = SourceMap::builder();
    b.push(3, 2..5);
    assert_eq!(b.finish().extent(), Some(2..5));
    assert_eq!(SourceMap::default().extent(), None);
}

#[test]
fn a_replaced_part_stands_for_its_source_as_one_piece() {
    // "see alt end" from the source, "alt" shown as 8 bytes.
    let map = SourceMap::identity(11, 100).replace(4..7, 8);
    assert_eq!(map.text_range(100..111), 0..16);
    assert_eq!(map.text_range(104..107), 4..12);
    assert_eq!(map.to_source(5), 104);
    assert_eq!(map.to_source(11), 107);
    assert_eq!(map.to_source(13), 108);
}
