use super::*;

#[test]
fn relative_addresses_resolve_against_the_files_folder() {
    let resolve = |file, href| resolve_relative(file, href);
    assert_eq!(
        resolve("docs/a/readme.md", "img/x.png"),
        Some("docs/a/img/x.png".into())
    );
    assert_eq!(
        resolve("docs/a/readme.md", "./x.png"),
        Some("docs/a/x.png".into())
    );
    assert_eq!(
        resolve("docs/a/readme.md", "../x.png"),
        Some("docs/x.png".into())
    );
    assert_eq!(
        resolve("readme.md", "x%20y.png?raw=1"),
        Some("x y.png".into())
    );
    assert_eq!(
        resolve("docs/a.md", "/assets/x.png"),
        Some("assets/x.png".into())
    );
}

#[test]
fn addresses_outside_the_project_do_not_resolve() {
    let resolve = |href| resolve_relative("docs/a.md", href);
    assert_eq!(resolve("../../x.png"), None);
    assert_eq!(resolve("https://example.com/x.png"), None);
    assert_eq!(resolve("data:image/png;base64,AAAA"), None);
    assert_eq!(resolve("file:///etc/passwd"), None);
    assert_eq!(resolve("C:/x.png"), None);
    assert_eq!(resolve("#section"), None);
    assert_eq!(resolve(""), None);
}

#[test]
fn links_carry_their_line() {
    let link = |href| file_link("docs/a.md", href);
    assert_eq!(
        link("../src/main.rs:42"),
        Some(FileLink {
            path: "src/main.rs".into(),
            line: Some(42)
        })
    );
    assert_eq!(
        link("b.md#L7-L9"),
        Some(FileLink {
            path: "docs/b.md".into(),
            line: Some(7)
        })
    );
    assert_eq!(link("b.md#heading").and_then(|l| l.line), None);
}

#[test]
fn front_matter_is_found_only_at_the_start() {
    let text = "---\ntitle: x\n---\n# Hi\n";
    assert_eq!(without_front_matter(text), "# Hi\n");
    assert_eq!(without_front_matter("+++\na = 1\n+++\nbody"), "body");
    assert_eq!(without_front_matter("\u{feff}---\na: 1\n...\nbody"), "body");
    // Unclosed, or not first: it is content.
    assert_eq!(without_front_matter("---\na: 1\n"), "---\na: 1\n");
    assert_eq!(
        without_front_matter("# T\n---\na: 1\n---\n"),
        "# T\n---\na: 1\n---\n"
    );
}

#[test]
fn a_document_of_only_hidden_text_renders_empty() {
    assert!(renders_empty(""));
    assert!(renders_empty("---\ntitle: x\n---\n\n<!-- note -->\n"));
    assert!(!renders_empty("---\ntitle: x\n---\ntext"));
    assert!(!renders_empty("<!-- a -->\n\n# Title"));
}
