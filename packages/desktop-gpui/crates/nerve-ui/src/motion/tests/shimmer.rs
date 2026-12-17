use super::*;

fn gpui_color(r: f32, g: f32, b: f32) -> Hsla {
    Hsla::from(Rgba { r, g, b, a: 1. })
}

#[test]
fn the_band_enters_and_leaves_beyond_the_label() {
    // The web's gradient: the centre travels from -0.5 to 1.5 label widths,
    // so the label rests unlit at both ends of the 2.6 s cycle.
    assert_eq!(band_center(0.), -0.5);
    assert_eq!(band_center(1.), 1.5);
    assert_eq!(band_weight(0., band_center(0.)), 0.);
    assert_eq!(band_weight(1., band_center(1.)), 0.);
    assert_eq!(band_weight(0.5, 0.5), 1.);
    assert_eq!(band_weight(0.5 + 0.36, 0.5), 0.);
}

#[test]
fn characters_light_up_in_order_as_the_band_passes() {
    let text = "Thinking";
    let lit_at = |e: f32| -> Vec<usize> {
        highlights(text, e, gpui_color(0.5, 0.5, 0.5), gpui_color(1., 1., 1.))
            .into_iter()
            .map(|(range, _)| range.start)
            .collect()
    };
    assert!(lit_at(0.).is_empty());
    assert!(lit_at(1.).is_empty());
    let early = lit_at(0.3);
    let late = lit_at(0.7);
    assert!(!early.is_empty() && !late.is_empty());
    assert!(early.iter().sum::<usize>() / early.len() < late.iter().sum::<usize>() / late.len());
}

#[test]
fn highlight_ranges_are_byte_ranges_on_char_boundaries() {
    let text = "héllo… 😀";
    for step in 0..=20 {
        for (range, _) in highlights(text, step as f32 / 20., Hsla::default(), Hsla::default()) {
            assert!(text.is_char_boundary(range.start) && text.is_char_boundary(range.end));
        }
    }
}

#[test]
fn mix_interpolates_between_the_resting_and_lit_colours() {
    let muted = gpui_color(0.2, 0.2, 0.2);
    let lit = gpui_color(1., 1., 1.);
    let half = Rgba::from(mix(muted, lit, 0.5));
    assert!((half.r - 0.6).abs() < 1e-3);
    assert_eq!(Rgba::from(mix(muted, lit, 0.)).r, Rgba::from(muted).r);
}
