use super::*;

#[test]
fn only_plain_names_are_files() {
    assert_eq!(file_name("/"), Some("index.html"));
    assert_eq!(file_name("/ab12/boot.js"), Some("ab12/boot.js"));
    for path in [
        "/../secrets",
        "/a/../../b",
        "/.env",
        "/a//b",
        "//etc/passwd",
        "/a%2fb",
        "/a\\b",
        "/c:/x",
        "",
    ] {
        assert_eq!(file_name(path), None, "{path}");
    }
}

#[test]
fn what_installing_needs_has_its_type() {
    assert_eq!(
        content_type("manifest.webmanifest"),
        "application/manifest+json"
    );
    assert_eq!(content_type("pwa-192x192.png"), "image/png");
}

#[test]
fn the_pages_font_has_its_type() {
    assert_eq!(content_type("ab12/Outfit-Regular.ttf"), "font/ttf");
}
