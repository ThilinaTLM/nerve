use super::*;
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
