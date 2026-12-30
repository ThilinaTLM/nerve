use gpui::{Font, TextRun, hsla, point, px};

use super::*;

fn run(len: usize, background: Option<Hsla>) -> TextRun {
    TextRun {
        len,
        font: Font::default(),
        color: hsla(0., 0., 1., 1.),
        background_color: background,
        underline: None,
        strikethrough: None,
    }
}

#[test]
fn a_span_and_its_padding_become_one_frame() {
    let tint = hsla(0., 0., 1., 0.14);
    let mut runs = [
        run(3, None),
        run(2, Some(tint)),
        run(4, Some(tint)),
        run(5, None),
    ];
    let frames = take_frames(&mut runs);
    assert_eq!(
        frames,
        vec![Frame {
            range: 3..9,
            color: tint,
            chip: None,
        }]
    );
    assert!(runs.iter().all(|r| r.background_color.is_none()));
}

#[test]
fn spans_apart_or_of_another_colour_stay_separate() {
    let (a, b) = (hsla(0., 0., 1., 0.14), hsla(0., 0., 1., 0.07));
    let mut runs = [
        run(2, Some(a)),
        run(1, None),
        run(2, Some(a)),
        run(2, Some(b)),
    ];
    let ranges: Vec<_> = take_frames(&mut runs)
        .into_iter()
        .map(|f| f.range)
        .collect();
    assert_eq!(ranges, vec![0..2, 3..5, 5..7]);
}

/// Glyph starts and ends as `TextLayout::position_for_index` reports them for
/// monospace text of 10px glyphs and 20px lines wrapped before the byte
/// offsets in `breaks`: an index at a break sits at the end of the line before.
fn laid_out(text: &str, breaks: &[usize], left: f32) -> Vec<(Point<Pixels>, Point<Pixels>)> {
    let position = |ix: usize| {
        let line = breaks.iter().take_while(|&&b| b < ix).count();
        let start = if line == 0 { 0 } else { breaks[line - 1] };
        let cols = text[start..ix].chars().count();
        point(px(left + cols as f32 * 10.), px(line as f32 * 20.))
    };
    text.char_indices()
        .map(|(ix, ch)| (position(ix), position(ix + ch.len_utf8())))
        .collect()
}

/// `(x, y, width)` of each box.
fn boxes(text: &str, breaks: &[usize]) -> Vec<(f32, f32, f32)> {
    glyph_boxes(laid_out(text, breaks, 5.), px(5.), px(2.), px(16.))
        .iter()
        .map(|b| (b.origin.x.into(), b.origin.y.into(), b.size.width.into()))
        .collect()
}

#[test]
fn an_unwrapped_span_is_one_box() {
    assert_eq!(boxes("code", &[]), [(5., 2., 40.)]);
}

#[test]
fn a_wrap_after_a_hyphen_splits_at_the_glyphs() {
    // "native-command-" / "tabs.md": the 't' starts the second line.
    let text = "native-command-tabs.md";
    assert_eq!(boxes(text, &[15]), [(5., 2., 150.), (5., 22., 70.)]);
}

#[test]
fn a_wrap_after_a_space_keeps_the_space_on_the_first_line() {
    assert_eq!(boxes("ab cd", &[3]), [(5., 2., 30.), (5., 22., 20.)]);
}

#[test]
fn a_mid_word_break_splits_at_the_glyphs() {
    assert_eq!(boxes("abcdef", &[2]), [(5., 2., 20.), (5., 22., 40.)]);
}

#[test]
fn a_span_wrapping_over_three_lines_has_three_boxes() {
    assert_eq!(
        boxes("aaa-bbb-cc", &[4, 8]),
        [(5., 2., 40.), (5., 22., 40.), (5., 42., 20.)]
    );
}

#[test]
fn multi_byte_glyphs_wrap_by_character() {
    // "é" is 2 bytes and "日" 3: the break falls before "日" at byte 3.
    assert_eq!(boxes("é-日本", &[3]), [(5., 2., 20.), (5., 22., 20.)]);
}
