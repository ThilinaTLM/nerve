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
    let framed = framed(&paragraph(source)).into_owned();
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
    assert!(matches!(framed(&inline), Cow::Borrowed(_)));
}

fn images(inline: &Inline) -> Vec<&str> {
    inline
        .images
        .iter()
        .map(|i| &inline.text[i.range.clone()])
        .collect()
}

/// An image's text with the room for its icon and its end.
fn chip(text: &str) -> String {
    format!(
        "{}{text}{}",
        PAD_STR.repeat(CHIP_START),
        PAD_STR.repeat(CHIP_END)
    )
}

#[test]
fn images_become_chips_that_open_them() {
    let framed = framed(&paragraph("![One **b**](a.png)![Two](/b.png) end")).into_owned();
    let (one, two) = (chip("One b"), chip("Two"));
    assert_eq!(framed.text, format!("{one}{two} end"));
    assert_eq!(images(&framed), [&one, &two]);
    assert_eq!(linked(&framed), [&one, &two]);
    assert!(framed.links.iter().all(|l| l.image));
    let covered: usize = framed.segments.iter().map(|s| s.len).sum();
    assert_eq!(covered, framed.text.len());
}

#[test]
fn an_image_in_a_link_opens_the_link_and_embedded_data_nothing() {
    let badge = framed(&paragraph("[![CI](badge.svg)](https://ci.test)")).into_owned();
    assert_eq!(badge.links.len(), 1);
    assert_eq!(badge.links[0].href, "https://ci.test");
    let data = framed(&paragraph("![Dot](data:image/png;base64,AAAA)")).into_owned();
    assert_eq!(images(&data), [&chip("Dot")]);
    assert!(data.links.is_empty());
}
