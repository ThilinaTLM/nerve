//! Mirrors `ui-kit/src/lib/display/file-display.test.ts`.

use super::*;

#[test]
fn render_kinds_follow_the_extension() {
    for path in [
        "README.md",
        "docs/guide.markdown",
        "notes.mdown",
        "legacy.mkd",
        "README.MD?raw=1#intro",
    ] {
        assert_eq!(render_kind(path), Some(RenderKind::Markdown), "{path}");
        assert_eq!(
            default_display_mode(path, None, None),
            DisplayMode::Rendered
        );
    }
    for path in [
        "architecture.mmd",
        "docs/flow.mermaid",
        "FLOW.MMD?raw=1#diagram",
    ] {
        assert_eq!(render_kind(path), Some(RenderKind::Mermaid), "{path}");
        assert_eq!(
            default_display_mode(path, None, None),
            DisplayMode::Rendered
        );
    }
    // HTML is code with Open in browser.
    for path in [
        "wireframe.html",
        "mockups/index.htm",
        "INDEX.HTML?raw=1#header",
        "preview.HTM",
    ] {
        assert_eq!(render_kind(path), Some(RenderKind::Html), "{path}");
        assert_eq!(default_display_mode(path, None, None), DisplayMode::Source);
    }
    for path in ["README", "notes.txt", ".md", "dir.md/file"] {
        let expect = if path == ".md" {
            Some(RenderKind::Markdown)
        } else {
            None
        };
        // Like the web, a dotfile named `.md` still has the extension.
        assert_eq!(render_kind(path), expect, "{path}");
    }
    assert_eq!(
        default_display_mode("README", None, None),
        DisplayMode::Source
    );
}

#[test]
fn empty_previews_and_targeted_lines_open_the_source() {
    let mode = |path, text| default_display_mode(path, Some(text), None);
    assert_eq!(mode("README.md", ""), DisplayMode::Source);
    assert_eq!(mode("README.md", "  \n\n"), DisplayMode::Source);
    assert_eq!(
        mode("README.md", "---\ntitle: x\n---\n<!-- todo -->\n"),
        DisplayMode::Source
    );
    assert_eq!(mode("README.md", "# Title"), DisplayMode::Rendered);
    assert_eq!(mode("flow.mmd", "%% draft\n"), DisplayMode::Source);
    assert_eq!(mode("flow.mmd", "graph TD; A-->B"), DisplayMode::Rendered);
    assert_eq!(mode("icon.svg", ""), DisplayMode::Source);
    assert_eq!(mode("icon.svg", "<svg/>"), DisplayMode::Rendered);
    assert_eq!(mode("index.html", "<p>x</p>"), DisplayMode::Source);
    assert_eq!(
        default_display_mode("README.md", Some("# Title"), Some(12)),
        DisplayMode::Source
    );
}

#[test]
fn both_views_for_markdown_mermaid_and_svg_only() {
    for path in ["README.md", "flow.mmd", "icon.svg"] {
        assert!(has_rendered_view(path), "{path}");
    }
    for path in ["index.html", "main.rs", "photo.png", "PDF.pdf"] {
        assert!(!has_rendered_view(path), "{path}");
    }
}

#[test]
fn detects_empty_rendered_content() {
    assert!(is_rendered_content_empty(RenderKind::Markdown, "<!-- open"));
    assert!(!is_rendered_content_empty(
        RenderKind::Markdown,
        "text <!-- c -->"
    ));
    assert!(is_rendered_content_empty(RenderKind::Html, " "));
}

#[test]
fn kind_comes_from_the_reply_and_the_extension() {
    let kind = |response_type, binary, truncated, path| {
        file_kind(&Typed {
            response_type,
            binary,
            truncated,
            path,
        })
    };
    assert_eq!(
        kind(ResponseType::Text, false, false, "a.rs"),
        FileKind::Code
    );
    assert_eq!(
        kind(ResponseType::Text, false, false, "a.md"),
        FileKind::Markdown
    );
    assert_eq!(
        kind(ResponseType::Text, false, false, "a.svg"),
        FileKind::Svg
    );
    assert_eq!(
        kind(ResponseType::Text, false, false, "a.html"),
        FileKind::Html
    );
    assert_eq!(
        kind(ResponseType::Image, false, false, "a.png"),
        FileKind::Image
    );
    assert_eq!(
        kind(ResponseType::Video, false, false, "a.mp4"),
        FileKind::Video
    );
    assert_eq!(
        kind(ResponseType::Audio, false, false, "a.mp3"),
        FileKind::Audio
    );
    // A PDF, and an image over the inline limit, are `binary` in the reply.
    assert_eq!(
        kind(ResponseType::Binary, true, false, "a.PDF"),
        FileKind::Pdf
    );
    assert_eq!(
        kind(ResponseType::Binary, true, true, "big.png"),
        FileKind::Image
    );
    assert_eq!(
        kind(ResponseType::Binary, true, false, "a.bin"),
        FileKind::Binary
    );
    assert_eq!(
        kind(ResponseType::Binary, true, true, "a.bin"),
        FileKind::TooLarge
    );
}
