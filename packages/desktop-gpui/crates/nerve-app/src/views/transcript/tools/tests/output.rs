use gpui::{TextRun, hsla};

use super::*;

#[test]
fn head_keeps_the_first_lines() {
    assert_eq!(head_lines("a\nb\nc\n", 2), "a\nb");
    assert_eq!(head_lines("a\nb", 6), "a\nb");
    assert_eq!(head_lines("", 6), "");
}

fn plain(len: usize) -> TextRun {
    TextRun {
        len,
        font: gpui::Font::default(),
        color: hsla(0., 0., 1., 1.),
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

#[test]
fn fades_split_runs_and_scale_their_alpha() {
    let runs = apply_fades(vec![plain(4), plain(6)], [(2..7, 0.5)]);
    let lens: Vec<usize> = runs.iter().map(|r| r.len).collect();
    let alphas: Vec<f32> = runs.iter().map(|r| r.color.a).collect();
    assert_eq!(lens, vec![2, 2, 3, 3]);
    assert_eq!(alphas, vec![1., 0.5, 0.5, 1.]);
}
