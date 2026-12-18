//! Cases from `ui-kit/src/lib/terminal/ansi.test.ts` (URL linkifying is not
//! used by tool output and is not ported).

use super::*;

fn styled(input: &str) -> Vec<(String, AnsiStyle)> {
    let parsed = parse(input);
    parsed
        .spans
        .iter()
        .map(|(range, style)| (parsed.text[range.clone()].to_string(), *style))
        .collect()
}

#[test]
fn plain_text_passes_through() {
    let parsed = parse("<script>alert(\"x\")</script> & done");
    assert_eq!(parsed.text, "<script>alert(\"x\")</script> & done");
    assert!(parsed.spans.is_empty());
}

#[test]
fn renders_common_sgr_colors_and_styles_without_raw_escapes() {
    let parsed = parse("\x1b[2m10:49 AM\x1b[22m \x1b[32mready\x1b[39m");
    assert_eq!(parsed.text, "10:49 AM ready");
    let spans = styled("\x1b[2m10:49 AM\x1b[22m \x1b[32mready\x1b[39m");
    assert_eq!(spans[0].0, "10:49 AM");
    assert!(spans[0].1.dim);
    assert_eq!(spans[1].0, "ready");
    assert_eq!(spans[1].1.fg, Some(AnsiColor::Palette(2)));
}

#[test]
fn routes_the_low_256_color_indices_through_the_palette() {
    assert_eq!(
        styled("\x1b[38;5;1mred")[0].1.fg,
        Some(AnsiColor::Palette(1))
    );
    assert_eq!(
        styled("\x1b[38;5;12mblue")[0].1.fg,
        Some(AnsiColor::Palette(12))
    );
    assert_eq!(
        styled("\x1b[48;5;2mbg")[0].1.bg,
        Some(AnsiColor::Palette(2))
    );
    // 208 = 16 + 5*36 + 2*6 + 0 → (255, 135, 0).
    assert_eq!(
        styled("\x1b[38;5;208morange")[0].1.fg,
        Some(AnsiColor::Rgb(255, 135, 0))
    );
}

#[test]
fn truecolor_consumes_its_parameters() {
    let spans = styled("\x1b[38;2;10;20;30;1mx");
    assert_eq!(spans[0].1.fg, Some(AnsiColor::Rgb(10, 20, 30)));
    assert!(spans[0].1.bold);
}

#[test]
fn strips_unsupported_csi_and_osc_controls() {
    let parsed = parse("a\x1b[2Kb\x1b]0;title\x07c\x1b[31md");
    assert_eq!(parsed.text, "abcd");
    assert_eq!(
        styled("a\x1b[2Kb\x1b]0;title\x07c\x1b[31md"),
        vec![(
            "d".to_string(),
            AnsiStyle {
                fg: Some(AnsiColor::Palette(1)),
                ..AnsiStyle::default()
            }
        )]
    );
}

#[test]
fn an_unterminated_sequence_drops_the_rest() {
    assert_eq!(parse("ok\x1b[31").text, "ok");
    assert_eq!(parse("ok\x1b]0;title").text, "ok");
}

#[test]
fn reset_clears_everything() {
    let spans = styled("\x1b[1;31ma\x1b[0mb");
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].0, "a");
    assert_eq!(parse("\x1b[1;31ma\x1b[0mb").text, "ab");
}
