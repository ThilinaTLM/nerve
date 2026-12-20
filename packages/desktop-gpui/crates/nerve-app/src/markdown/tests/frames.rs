use gpui::{Font, TextRun, hsla};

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
            color: tint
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
