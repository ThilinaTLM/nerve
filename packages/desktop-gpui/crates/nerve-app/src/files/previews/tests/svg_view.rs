use super::*;

#[test]
fn size_comes_from_width_and_height_or_the_view_box() {
    let size = |svg| svg_size(svg).map(|s| (s.width, s.height, s.view_width, s.view_height));
    assert_eq!(
        size(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="60px" viewBox="0 0 24 12">"#
        ),
        Some((120., 60., 24., 12.))
    );
    assert_eq!(
        size("<?xml version='1.0'?><svg viewBox='0 0 24 16'>"),
        Some((24., 16., 24., 16.))
    );
    assert_eq!(
        size(r#"<svg width="48" viewBox="0 0 24 12">"#),
        Some((48., 24., 24., 12.))
    );
    assert_eq!(
        size(r#"<svg width="1in" height="1in">"#),
        Some((96., 96., 96., 96.))
    );
    assert_eq!(size(r#"<svg width="100%" height="100%">"#), None);
    assert_eq!(size("<div>"), None);
}

#[test]
fn attribute_names_match_whole_words() {
    // `stroke-width` on the root is not its width.
    let size = svg_size(r#"<svg stroke-width="9" viewBox="0 0 10 10">"#).unwrap();
    assert_eq!((size.width, size.height), (10., 10.));
}
