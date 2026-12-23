use super::*;

const SIZE: f32 = 10.0;
const ADVANCE: f32 = 5.0;

/// Horizontal glyphs for `text` from (x, baseline y), one per character.
fn word(text: &str, x: f32, y: f32) -> Vec<RawGlyph> {
    text.chars()
        .enumerate()
        .map(|(i, c)| glyph(c.to_string(), x + i as f32 * ADVANCE, y, ADVANCE))
        .collect()
}

fn glyph(text: String, x: f32, y: f32, advance: f32) -> RawGlyph {
    let (top, bottom) = (y - 0.88 * SIZE, y + 0.22 * SIZE);
    RawGlyph {
        text,
        quad: [
            (x, bottom),
            (x + advance, bottom),
            (x + advance, top),
            (x, top),
        ],
        dir: (1.0, 0.0),
        size: SIZE,
    }
}

fn text_of(glyphs: Vec<Vec<RawGlyph>>) -> String {
    layout(&glyphs.concat()).text
}

#[test]
fn synthesizes_spaces_from_gaps_and_dropped_space_glyphs() {
    let mut glyphs = word("hello", 0.0, 20.0);
    glyphs.extend(word("world", 30.0, 20.0));
    glyphs.extend(word("a", 60.0, 20.0));
    glyphs.push(glyph(" ".into(), 65.0, 20.0, 1.0));
    glyphs.extend(word("b", 65.5, 20.0));
    assert_eq!(layout(&glyphs).text, "hello world a b");
}

#[test]
fn orders_lines_top_to_bottom_whatever_the_drawing_order() {
    let text = text_of(vec![word("second", 0.0, 34.0), word("first", 0.0, 20.0)]);
    assert_eq!(text, "first\nsecond");
}

#[test]
fn keeps_two_columns_apart() {
    // Lines drawn row by row (left, right, left, right): the left column
    // must read in full before the right one.
    let mut glyphs = word("Title spanning both columns of the page", 0.0, 10.0);
    for row in 0..3 {
        let y = 40.0 + row as f32 * 12.0;
        glyphs.extend(word(&format!("left{row}"), 0.0, y));
        glyphs.extend(word(&format!("right{row}"), 120.0, y));
    }
    glyphs.extend(word("Footer spanning both columns of the page", 0.0, 120.0));
    assert_eq!(
        layout(&glyphs).text,
        "Title spanning both columns of the page\nleft0\nleft1\nleft2\nright0\nright1\nright2\nFooter spanning both columns of the page"
    );
}

#[test]
fn a_full_width_rule_between_sections_restarts_the_columns() {
    let mut glyphs = Vec::new();
    for (section, top) in [(0, 10.0), (1, 80.0)] {
        for row in 0..2 {
            let y = top + row as f32 * 12.0;
            glyphs.extend(word(&format!("l{section}{row}"), 0.0, y));
            glyphs.extend(word(&format!("r{section}{row}"), 120.0, y));
        }
    }
    glyphs.extend(word(
        "Full width heading between the two sections here",
        0.0,
        55.0,
    ));
    assert_eq!(
        layout(&glyphs).text,
        "l00\nl01\nr00\nr01\nFull width heading between the two sections here\nl10\nl11\nr10\nr11"
    );
}

#[test]
fn drops_duplicate_glyphs_and_unmapped_text() {
    let mut glyphs = word("bold", 0.0, 20.0);
    // Fill then stroke of the same text.
    glyphs.extend(word("bold", 0.0, 20.0));
    glyphs.push(glyph("\u{0}".into(), 40.0, 20.0, ADVANCE));
    assert_eq!(layout(&glyphs).text, "bold");
}

#[test]
fn expands_ligatures_and_splits_their_box() {
    let mut glyphs = vec![glyph("\u{FB01}".into(), 0.0, 20.0, 10.0)];
    glyphs.extend(word("nd", 10.0, 20.0));
    let page = layout(&glyphs);
    assert_eq!(page.text, "find");
    assert_eq!(page.chars[0].rect.x0, 0.0);
    assert_eq!(page.chars[0].rect.x1, 5.0);
    assert_eq!(page.chars[1].rect.x0, 5.0);
}

#[test]
fn superscripts_stay_on_their_line() {
    let mut glyphs = word("x", 0.0, 20.0);
    let mut sup = glyph("2".into(), 5.0, 16.5, 3.5);
    sup.size = 7.0;
    for p in &mut sup.quad {
        p.1 = 16.5 + (p.1 - 16.5) * 0.7;
    }
    glyphs.push(sup);
    glyphs.extend(word("+y", 8.5, 20.0));
    assert_eq!(layout(&glyphs).text, "x2+y");
}

#[test]
fn chars_map_to_bytes_and_boxes() {
    let mut glyphs = word("ab", 0.0, 20.0);
    glyphs.extend(word("日本", 20.0, 20.0));
    glyphs.extend(word("cd", 0.0, 34.0));
    let page = layout(&glyphs);
    assert_eq!(page.text, "ab 日本\ncd");
    assert_eq!(page.chars.len(), page.text.chars().count());
    assert_eq!(page.chars[2].kind, CharKind::Space);
    // The space covers the gap between the words.
    assert_eq!((page.chars[2].rect.x0, page.chars[2].rect.x1), (10.0, 20.0));
    assert_eq!(page.chars[5].kind, CharKind::Break);
    assert_eq!(page.slice(3..5), "日本");
    assert_eq!(page.index_of_byte(page.text.find("cd").unwrap()), 6);
    assert_eq!(page.lines.len(), 2);
    assert_eq!(page.lines[0].chars, 0..5);
    assert_eq!(page.lines[1].chars, 6..8);
}

#[test]
fn rotated_pages_read_along_their_lines() {
    // A page turned 90° clockwise: lines run downwards, and successive lines
    // step leftwards.
    let turn = |g: RawGlyph| RawGlyph {
        quad: g.quad.map(|(x, y)| (200.0 - y, x)),
        dir: (0.0, 1.0),
        ..g
    };
    let mut glyphs: Vec<RawGlyph> = word("second", 0.0, 34.0).into_iter().map(turn).collect();
    glyphs.extend(word("first line", 0.0, 20.0).into_iter().map(turn));
    let page = layout(&glyphs);
    assert_eq!(page.text, "first line\nsecond");
}

#[test]
fn a_rotated_margin_stamp_reads_after_the_body() {
    let mut glyphs = word("body text", 40.0, 20.0);
    glyphs.extend(word("stamp", 0.0, 100.0).into_iter().map(|g| RawGlyph {
        quad: g.quad.map(|(x, y)| (y - 90.0, 200.0 - x)),
        dir: (0.0, -1.0),
        ..g
    }));
    assert_eq!(layout(&glyphs).text, "body text\nstamp");
}

#[test]
fn an_empty_page_has_no_text() {
    let page = layout(&[]);
    assert!(page.is_empty());
    assert!(page.lines.is_empty());
}

#[test]
fn unmapped_glyphs_hold_a_line_together_without_text() {
    let mut glyphs = word("abc", 0.0, 20.0);
    glyphs.push(glyph(String::new(), 15.0, 20.0, 10.0));
    glyphs.push(glyph(String::new(), 25.0, 20.0, 10.0));
    glyphs.extend(word("def", 35.0, 20.0));
    glyphs.extend(word("next line spanning wide", 0.0, 34.0));
    assert_eq!(layout(&glyphs).text, "abcdef\nnext line spanning wide");
}

#[test]
fn a_line_with_only_unmapped_glyphs_adds_nothing() {
    let mut glyphs = word("a", 0.0, 20.0);
    glyphs.push(glyph(String::new(), 0.0, 40.0, 5.0));
    let page = layout(&glyphs);
    assert_eq!(page.text, "a");
    assert_eq!(page.lines.len(), 1);
}
