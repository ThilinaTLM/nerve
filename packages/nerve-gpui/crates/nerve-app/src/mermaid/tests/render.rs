use super::*;
use crate::mermaid::diagrams::svg_size;
use nerve_ui::theme::ThemeId;

fn render(source: &str) -> Result<String> {
    let theme = DiagramTheme::of(&Theme::new(ThemeId::NerveDark));
    render_svg(source, &theme, &diagram_svg_renderer())
}

#[test]
fn renders_a_state_diagram_in_the_app_font_and_colours() {
    let svg = render("stateDiagram-v2\n  [*] --> Ready: start\n  Ready --> [*]").unwrap();
    assert!(svg.starts_with("<svg"), "{svg}");
    assert!(svg.contains(FONT_SANS), "{svg}");
    assert!(!svg.contains("<foreignObject"), "{svg}");
}

/// Syntax merman's compact emitter rejects, so each needs a Cargo feature.
#[test]
fn renders_syntax_beyond_the_compact_emitter() {
    let flow = "flowchart LR\n  A[One] --> B[Two]";
    for (name, source) in [
        (
            "entities",
            "flowchart LR\n  A --> B[\"Entity&lt;App&gt;\"]".to_owned(),
        ),
        ("ampersand", "flowchart LR\n  A --> B[\"a & b\"]".into()),
        (
            "markdown label",
            "flowchart LR\n  A --> B[\"`**bold** text`\"]".into(),
        ),
        ("actor", "sequenceDiagram\n  actor A\n  A->>B: hi".into()),
        ("generic class", "classDiagram\n  class A~T~".into()),
        (
            "architecture",
            "architecture-beta\n  service a(server)[A]\n  service b(database)[B]\n  a:R -- L:b"
                .into(),
        ),
        (
            "hand-drawn look",
            format!("---\nconfig:\n  look: handDrawn\n---\n{flow}"),
        ),
        (
            "dagre layout",
            format!("---\nconfig:\n  layout: dagre\n---\n{flow}"),
        ),
        (
            "cose-bilkent layout",
            "---\nconfig:\n  layout: cose-bilkent\n---\nmindmap\n  root((r))\n    a\n    b".into(),
        ),
    ] {
        let svg = render(&source).unwrap_or_else(|error| panic!("{name}: {error:#}"));
        assert!(svg.contains(FONT_SANS), "{name}: {svg}");
        assert!(svg_size(&svg).is_some(), "{name}: {svg}");
        // The rasterizer skips these selectors, which style arrow heads.
        assert!(!svg.contains("[id$="), "{name}: {svg}");
        // It also skips HTML labels.
        assert!(!svg.contains("<foreignObject"), "{name}: {svg}");
    }
}

#[test]
fn reports_parse_errors() {
    let error = render("flowchart TD\n  A -->").unwrap_err();
    assert!(error_summary(&error).contains("parse error"), "{error:#}");
}

#[test]
fn hex_composites_translucent_colours() {
    let under: Hsla = Rgba {
        r: 0.,
        g: 0.,
        b: 0.,
        a: 1.,
    }
    .into();
    let half_white: Hsla = Rgba {
        r: 1.,
        g: 1.,
        b: 1.,
        a: 0.5,
    }
    .into();
    assert_eq!(hex_over(half_white, under), "#808080");
}
