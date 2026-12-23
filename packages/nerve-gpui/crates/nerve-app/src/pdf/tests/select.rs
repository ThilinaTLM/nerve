use super::*;
use crate::pdf::text::{RawGlyph, layout};

/// Lines of 5-point-wide, 10-point glyphs, 14 points apart.
fn page(lines: &[&str]) -> PageText {
    let mut glyphs = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        let y = 20.0 + row as f32 * 14.0;
        for (i, c) in line.chars().enumerate() {
            let x = i as f32 * 5.0;
            if c != ' ' {
                glyphs.push(RawGlyph {
                    text: c.to_string(),
                    quad: [
                        (x, y + 2.2),
                        (x + 5.0, y + 2.2),
                        (x + 5.0, y - 8.8),
                        (x, y - 8.8),
                    ],
                    dir: (1.0, 0.0),
                    size: 10.0,
                });
            }
        }
    }
    layout(&glyphs)
}

#[test]
fn hits_the_nearest_boundary_and_knows_margins() {
    let text = page(&["hello world", "second"]);
    // Left half of the "e" of hello: before it.
    assert_eq!(hit_page(&text, (6.0, 16.0)), Some((1, true)));
    // Right half: after it.
    assert_eq!(hit_page(&text, (9.0, 16.0)), Some((2, true)));
    // Far right of the first line: its end, off the text.
    assert_eq!(hit_page(&text, (200.0, 16.0)), Some((11, false)));
    // Below everything: the last line.
    assert_eq!(hit_page(&text, (2.0, 300.0)), Some((12, false)));
    assert_eq!(hit_page(&PageText::default(), (0.0, 0.0)), None);
}

#[test]
fn words_and_lines() {
    let text = page(&["hello world", "second"]);
    assert_eq!(text.slice(unit_at(&text, 7, Unit::Word)), "world");
    // The boundary right after a word still means the word.
    assert_eq!(text.slice(unit_at(&text, 5, Unit::Word)), "hello");
    assert_eq!(text.slice(unit_at(&text, 13, Unit::Block)), "second");
}

#[test]
fn ranges_split_by_page_and_line() {
    let range = TextPos::new(1, 3)..TextPos::new(3, 2);
    assert_eq!(page_range(&range, 0, 10), None);
    assert_eq!(page_range(&range, 1, 10), Some(3..10));
    assert_eq!(page_range(&range, 2, 10), Some(0..10));
    assert_eq!(page_range(&range, 3, 10), Some(0..2));
    let all = TextPos::new(0, 0)..TextPos::new(0, END);
    assert_eq!(page_range(&all, 0, 7), Some(0..7));

    let text = page(&["hello world", "second"]);
    let rects = range_rects(&text, 6..15);
    assert_eq!(rects.len(), 2);
    assert_eq!((rects[0].x0, rects[0].x1), (30.0, 55.0));
    assert_eq!((rects[1].x0, rects[1].x1), (0.0, 15.0));
}

#[test]
fn copies_pages_joined_by_a_blank_line() {
    let pages = [page(&["one two", "three"]), page(&[]), page(&["four"])];
    let pages: Vec<_> = pages.into_iter().map(Arc::new).collect();
    let range = TextPos::new(0, 4)..TextPos::new(2, 2);
    assert_eq!(
        selected_text(&range, |p| pages[p].clone()),
        "two\nthree\n\nfo"
    );
}
