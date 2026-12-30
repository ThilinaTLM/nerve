//! Cases from `path-links.test.ts`.

use super::*;

#[test]
fn parses_local_file_hrefs() {
    assert_eq!(
        parse_local_file_href("file:///C:/Users/me/My%20Repo/App.svelte").as_deref(),
        Some("C:/Users/me/My Repo/App.svelte")
    );
    assert_eq!(
        parse_local_file_href("file://server/share/App.svelte").as_deref(),
        Some("//server/share/App.svelte")
    );
    assert_eq!(
        parse_local_file_href("file:///home/me/a.rs").as_deref(),
        Some("/home/me/a.rs")
    );
    assert_eq!(
        parse_local_file_href("src/App.svelte?raw").as_deref(),
        Some("src/App.svelte")
    );
    assert_eq!(
        parse_local_file_href("C:\\repo\\a.rs").as_deref(),
        Some("C:\\repo\\a.rs")
    );
}

#[test]
fn ignores_external_protocols_and_anchors() {
    for href in [
        "https://example.test/App.svelte",
        "javascript:alert(1)",
        "JaVaScRiPt:alert(1)",
        "vbscript:msgbox(1)",
        "data:text/html,hello",
        "mailto:hello@example.test",
        "#fragment",
        "",
    ] {
        assert_eq!(parse_local_file_href(href), None, "{href}");
    }
}

#[test]
fn splits_line_suffixes_without_treating_drive_letters_as_lines() {
    assert_eq!(
        split_path_line_suffix("src/App.svelte:42"),
        ("src/App.svelte", Some(42))
    );
    assert_eq!(
        split_path_line_suffix("C:\\Users\\me\\repo\\src\\App.svelte:42"),
        ("C:\\Users\\me\\repo\\src\\App.svelte", Some(42))
    );
    assert_eq!(split_path_line_suffix("C:"), ("C:", None));
    assert_eq!(split_path_line_suffix("a.rs:0"), ("a.rs:0", None));
    assert_eq!(split_path_line_suffix("a.rs:x"), ("a.rs:x", None));
}

#[test]
fn relative_images_are_project_paths() {
    let relative = |src| relative_image(src);
    assert_eq!(
        relative("local/qa/a%20b.png").as_deref(),
        Some("local/qa/a b.png")
    );
    assert_eq!(relative("./a.png").as_deref(), Some("a.png"));
    assert_eq!(relative("../a.png").as_deref(), Some("../a.png"));
    assert_eq!(relative("/tmp/a.png"), None);
    assert_eq!(relative("https://x.test/a.png"), None);
}
