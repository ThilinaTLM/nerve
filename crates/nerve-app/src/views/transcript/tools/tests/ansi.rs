//! Cases from `ui-kit/src/lib/terminal/ansi.test.ts` (including the URL
//! linkifier used by the log view).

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

#[test]
fn finds_only_http_urls_and_trims_sentence_punctuation() {
    let text = "Open http://127.0.0.1:5173/docs, https://example.test/a_(b). or file:///tmp/log";
    let urls: Vec<(Range<usize>, String)> = find_urls(text)
        .into_iter()
        .map(|link| (link.range, link.url))
        .collect();
    assert_eq!(
        urls,
        vec![
            (5..31, "http://127.0.0.1:5173/docs".to_string()),
            (33..59, "https://example.test/a_(b)".to_string()),
        ]
    );
    let plain = find_urls("https://example.test");
    assert_eq!(plain.len(), 1);
    assert_eq!(plain[0].url, "https://example.test");
}

#[test]
fn finds_urls_across_ansi_style_changes() {
    let parsed = parse("\x1b[36mhttp://127.0.0.1:\x1b[1m5173\x1b[22m/\x1b[39m");
    let links = find_urls(&parsed.text);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].url, "http://127.0.0.1:5173/");
    assert_eq!(
        &parsed.text[links[0].range.clone()],
        "http://127.0.0.1:5173/"
    );
}

#[test]
fn trims_unbalanced_closing_brackets_and_rejects_invalid_hosts() {
    assert_eq!(
        find_urls("(https://example.test)")
            .into_iter()
            .map(|l| l.url)
            .collect::<Vec<_>>(),
        ["https://example.test"]
    );
    assert_eq!(
        find_urls("https://example.test/a_(b))")
            .into_iter()
            .map(|l| l.url)
            .collect::<Vec<_>>(),
        ["https://example.test/a_(b)"]
    );
    assert!(find_urls("http://[bad").is_empty());
}

#[test]
fn url_ranges_are_byte_offsets_in_utf8_text() {
    let text = "😀 https://example.test";
    let links = find_urls(text);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].range, 5..25);
    assert_eq!(&text[links[0].range.clone()], "https://example.test");
}

#[test]
fn only_web_pages_are_handed_to_the_system() {
    assert!(is_safe_web_url("https://example.com/a?b#c"));
    assert!(is_safe_web_url("HTTP://localhost:3747/"));
    for url in [
        "file:///home/u/tool.desktop",
        "javascript:alert(1)",
        "vscode://x/y",
        "mailto:a@b.c",
        "//host/share",
        "/usr/bin/true",
    ] {
        assert!(!is_safe_web_url(url), "{url}");
    }
}
