//! The reference's `icon.test.ts`.

use super::*;

fn svg(attributes: &str, body: &str) -> String {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" {attributes}>{body}</svg>"#)
}

#[test]
fn unsafe_or_malformed_svgs_are_rejected() {
    let square = r#"viewBox="0 0 32 32""#;
    let long = "x".repeat(17 * 1024);
    for (attributes, body, expected) in [
        (square, long.as_str(), "larger"),
        (r#"viewBox="0 0 32 24""#, "", "square"),
        ("width='8'", "", "square"),
        (square, "<script>1</script>", "script"),
        (square, r#"<path onclick="x()"/>"#, "event"),
        (square, "<!-- <script>1</script> -->", "comments"),
        (
            square,
            r#"<use href="https://example.com/a.svg#b"/>"#,
            "outside",
        ),
        (
            square,
            r#"<path fill="url(https://example.com/g)"/>"#,
            "outside",
        ),
    ] {
        let problem = svg_problem(&svg(attributes, body)).unwrap_or_default();
        assert!(problem.contains(expected), "{body}: {problem}");
    }
    let local = r##"<path fill="url(#g)"/><use xlink:href="#g"/>"##;
    assert_eq!(svg_problem(&svg(square, local)), None);
}

#[test]
fn lucide_names_are_checked_with_the_extension_id_in_the_error() {
    let dist = Path::new("/nowhere");
    assert_eq!(check_icon("web", "globe", dist), Ok(()));
    let error = check_icon("acme", "box", dist).unwrap_err();
    assert!(error.starts_with("acme: unknown icon 'box'"), "{error}");
}
