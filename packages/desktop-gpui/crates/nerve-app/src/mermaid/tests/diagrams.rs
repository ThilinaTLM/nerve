use super::*;

#[test]
fn svg_size_reads_the_root_dimensions() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 5" width="715.5" height="591"><rect width="1"/></svg>"#;
    assert_eq!(svg_size(svg), Some((715.5, 591.)));
    assert_eq!(svg_size(r#"<svg width="0" height="4"></svg>"#), None);
    assert_eq!(svg_size("<g/>"), None);
}

#[test]
fn svg_size_of_a_responsive_root_is_its_view_box() {
    let svg = r#"<svg width="100%" viewBox="-8 -8 426.5 79"><rect/></svg>"#;
    assert_eq!(svg_size(svg), Some((426.5, 79.)));
}
