use super::*;

/// `text` shortened to `max` characters.
fn short(text: &str, max: usize) -> String {
    let (short, width) = shorten(text, max as f32, |_| 1.);
    assert_eq!(short.chars().count() as f32, width);
    assert!(width <= max as f32, "{short:?} is wider than {max}");
    short
}

#[test]
fn what_fits_is_whole() {
    assert_eq!(short("A screenshot of it", 18), "A screenshot of it");
}

#[test]
fn an_opening_that_says_it_is_an_image_goes_first() {
    assert_eq!(
        short("A screenshot of the models page", 20),
        "The models page"
    );
    assert_eq!(
        short("Screenshot showing the models page", 20),
        "The models page"
    );
    assert_eq!(
        short("Image settings of the project", 20),
        "Image … project"
    );
}

#[test]
fn an_opening_clause_is_a_title() {
    let alt = "Nerve on the desktop and on a phone: a conversation with reports, and more";
    assert_eq!(short(alt, 40), "Nerve on the desktop and on a phone…");
    // Too short to say much.
    assert_eq!(
        short("Before, with the old side panel still open", 24),
        "Before … still open"
    );
}

#[test]
fn the_middle_words_go_before_the_ends() {
    let alt = "The review dialog with nine items after trusting one and declining another";
    assert_eq!(short(alt, 40), "The review dialog … declining another");
}

#[test]
fn a_long_word_keeps_its_ends() {
    assert_eq!(
        short("screenshot-2026-12-30-at-noon.png", 15),
        "screens…oon.png"
    );
    assert_eq!(short("日本語日本語日本語", 5), "日本…本語");
    short("ab", 1);
}
