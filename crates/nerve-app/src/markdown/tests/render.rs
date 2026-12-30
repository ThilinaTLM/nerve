use super::*;
use crate::markdown::parse::parse;

fn paragraph(source: &str) -> Inline {
    match parse(source, 0).into_iter().next().map(|b| b.kind) {
        Some(BlockKind::Paragraph(inline)) => inline,
        other => panic!("not a paragraph: {other:?}"),
    }
}

fn linked(inline: &Inline) -> Vec<&str> {
    inline
        .links
        .iter()
        .map(|l| &inline.text[l.range.clone()])
        .collect()
}

#[test]
fn framing_pads_code_and_keeps_links_on_their_text() {
    let source = "`a` then [link](x) and [`code` link](y) end";
    let framed = padded(&paragraph(source), &[], false).into_owned();
    let pad = PAD_STR;
    assert_eq!(
        framed.text,
        format!("{pad}a{pad} then link and {pad}code{pad} link end")
    );
    assert_eq!(linked(&framed), ["link", &format!("{pad}code{pad} link")]);
    let covered: usize = framed.segments.iter().map(|s| s.len).sum();
    assert_eq!(covered, framed.text.len());
}

#[test]
fn text_without_code_is_not_copied() {
    let inline = paragraph("plain [link](x)");
    assert!(matches!(padded(&inline, &[], false), Cow::Borrowed(_)));
}

fn images(inline: &Inline) -> Vec<&str> {
    inline
        .images
        .iter()
        .map(|i| &inline.text[i.range.clone()])
        .collect()
}

/// The room for a chip.
fn chip(spaces: usize) -> String {
    PAD_STR.repeat(spaces)
}

#[test]
fn images_become_chips_that_open_them() {
    let source = "![One **b**](a.png)![Two](/b.png) `c` end";
    let shown = padded(&paragraph(source), &[9, 7], false).into_owned();
    let (one, two) = (chip(9), chip(7));
    assert_eq!(shown.text, format!("{one}{two} {PAD}c{PAD} end"));
    assert_eq!(images(&shown), [&one, &two]);
    assert_eq!(linked(&shown), [&one, &two]);
    assert!(shown.links.iter().all(|l| l.image));
    let covered: usize = shown.segments.iter().map(|s| s.len).sum();
    assert_eq!(covered, shown.text.len());
}

#[test]
fn a_chip_is_selected_whole() {
    let source = "a ![Some alt](a.png) b";
    // Also when the chip has as many bytes as the alt text.
    for spaces in [4, 9] {
        let shown = padded(&paragraph(source), &[spaces], false).into_owned();
        let range = shown.images[0].range.clone();
        let middle = range.start + PAD.len_utf8();
        let alt = source.find("Some").unwrap();
        assert_eq!(shown.map.to_source(middle), alt);
        assert_eq!(shown.map.to_source(range.end - PAD.len_utf8()), alt + 8);
        assert_eq!(shown.map.text_range(0..source.len()), 0..shown.text.len());
    }
}

#[test]
fn an_image_in_a_link_opens_the_link_and_embedded_data_nothing() {
    let badge = padded(
        &paragraph("[![CI](badge.svg)](https://ci.test)"),
        &[6],
        false,
    )
    .into_owned();
    assert_eq!(badge.links.len(), 1);
    assert_eq!(badge.links[0].href, "https://ci.test");
    let data = padded(
        &paragraph("![Dot](data:image/png;base64,AAAA)"),
        &[6],
        false,
    )
    .into_owned();
    assert_eq!(images(&data), [&chip(6)]);
    assert!(data.links.is_empty());
}

#[test]
fn an_html_picture_opens_the_variant_of_the_theme() {
    let html = r#"<picture><source media="(prefers-color-scheme: dark)" srcset="d.png"><img src="l.png" alt="Shot"></picture>"#;
    let inline = paragraph(html);
    let opens = |dark| padded(&inline, &[6], dark).links[0].href.clone();
    assert_eq!(
        (opens(false), opens(true)),
        ("l.png".into(), "d.png".into())
    );
}

#[test]
fn a_picture_keeps_its_proportions_at_the_size_it_asks_for() {
    assert_eq!(shown_size((800, 400), (None, None)), (800., 400.));
    assert_eq!(shown_size((800, 400), (Some(200), None)), (200., 100.));
    assert_eq!(shown_size((800, 400), (None, Some(20))), (40., 20.));
}
