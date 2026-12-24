use gpui::{Font, TextRun, hsla};
use nerve_ui::motion::FadeSegment;

use super::*;

fn decor(source: &str, fades: &[(Range<usize>, f32)]) -> StreamDecor {
    StreamDecor {
        fades: fades
            .iter()
            .map(|(range, alpha)| FadeSegment {
                range: range.clone(),
                alpha: *alpha,
            })
            .collect(),
        caret: false,
        source_end: source.trim_end().len(),
    }
}

#[test]
fn fades_align_with_the_end_of_the_text() {
    // "Hello **world**" renders "Hello world"; the fresh "rld**" is the
    // last five source bytes, so it covers the last five text bytes.
    let source = "Hello **world**";
    let d = decor(source, &[(10..15, 0.5)]);
    assert_eq!(d.text_fades("Hello world"), vec![(6..11, 0.5)]);
}

#[test]
fn trailing_whitespace_in_the_source_is_not_counted() {
    let source = "One two\n\n";
    let d = decor(source, &[(4..9, 0.2)]);
    assert_eq!(d.text_fades("One two"), vec![(4..7, 0.2)]);
}

#[test]
fn fades_never_split_a_character() {
    let source = "naïve";
    let d = decor(source, &[(3..source.len(), 0.5)]);
    let fades = d.text_fades("naïve");
    assert!(fades.iter().all(|(r, _)| "naïve".is_char_boundary(r.start)));
}

#[test]
fn fades_before_the_text_are_dropped() {
    let d = decor("aaaa\n\nbb", &[(0..4, 0.5)]);
    assert!(d.text_fades("bb").is_empty());
}

fn run(len: usize) -> TextRun {
    TextRun {
        len,
        font: Font::default(),
        color: hsla(0., 0., 0., 1.),
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

#[test]
fn fade_runs_split_at_range_edges() {
    let runs = fade_runs(vec![run(6), run(4)], &[(4..8, 0.5)]);
    let shape: Vec<(usize, f32)> = runs.iter().map(|r| (r.len, r.color.a)).collect();
    assert_eq!(shape, vec![(4, 1.), (2, 0.5), (2, 0.5), (2, 1.)]);
}
