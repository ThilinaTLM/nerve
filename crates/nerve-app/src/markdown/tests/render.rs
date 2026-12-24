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
