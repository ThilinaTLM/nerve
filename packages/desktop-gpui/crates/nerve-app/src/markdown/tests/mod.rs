use super::parse::BlockKind;
use super::*;

fn texts(doc: &MarkdownDoc) -> Vec<String> {
    doc.blocks()
        .map(|b| match &b.kind {
            BlockKind::Paragraph(p) => p.text.clone(),
            BlockKind::Heading(_, p) => format!("# {}", p.text),
            BlockKind::Code(c) => format!("```{}", c.text),
            other => format!("{other:?}"),
        })
        .collect()
}

const MESSAGE: &str = "# Title\n\nFirst paragraph.\n\nSecond **paragraph**.\n\n```rust\nfn main() {}\n\nlet x = 1;\n```\n\nLast para";

#[test]
fn streaming_prefix_equals_a_full_parse() {
    let mut doc = MarkdownDoc::new("", true);
    // Feed it in small chunks, like a stream.
    let mut at = 0;
    while at < MESSAGE.len() {
        at = (at + 7).min(MESSAGE.len());
        doc.update(&MESSAGE[..at], true);
    }
    let full = MarkdownDoc::new(MESSAGE, false);
    assert_eq!(texts(&doc), texts(&full));
    assert_eq!(doc.source(), MESSAGE);
}

#[test]
fn appending_parses_only_the_tail() {
    let body = "A paragraph of prose.\n\n".repeat(900);
    let mut doc = MarkdownDoc::new(&body, true);
    let before = doc.prefix.len();
    let mut source = format!("{body}tail");
    assert!(doc.update(&source, true));
    assert_eq!(doc.parsed_bytes(), "tail".len());
    assert_eq!(doc.prefix.len(), before);
    // Ten more characters: still O(tail), however long the message is.
    source.push_str("0123456789");
    assert!(doc.update(&source, true));
    assert_eq!(doc.parsed_bytes(), "tail0123456789".len());
    // A blank line moves the split: the finished paragraph is parsed once.
    source.push_str("\n\nnext");
    doc.update(&source, true);
    assert_eq!(
        doc.parsed_bytes(),
        "tail0123456789\n\n".len() + "next".len()
    );
    assert_eq!(doc.prefix.len(), before + 1);
    assert_eq!(doc.tail.len(), 1);
}

#[test]
fn any_other_change_parses_everything() {
    let mut doc = MarkdownDoc::new("one\n\ntwo", true);
    assert!(doc.update("uno\n\ntwo", true));
    assert_eq!(doc.parsed_bytes(), "uno\n\ntwo".len());
    // Finishing the stream re-parses once, without a split.
    assert!(doc.update("uno\n\ntwo", false));
    assert_eq!(doc.parsed_bytes(), "uno\n\ntwo".len());
    assert!(doc.tail.is_empty() || doc.split == 0);
    assert!(!doc.update("uno\n\ntwo", false));
}

#[test]
fn an_unchanged_source_is_not_an_update() {
    let mut doc = MarkdownDoc::new("a\n\nb", true);
    assert!(!doc.update("a\n\nb", true));
}

#[test]
fn a_fence_split_across_updates_is_not_cut_at_its_blank_line() {
    let mut doc = MarkdownDoc::new("```rust\nlet a = 1;\n", true);
    doc.update("```rust\nlet a = 1;\n\nlet b = 2;\n", true);
    assert_eq!(doc.prefix.len(), 0, "the open fence stays in the tail");
    doc.update("```rust\nlet a = 1;\n\nlet b = 2;\n```\n\nafter", true);
    assert_eq!(doc.prefix.len(), 1);
    assert!(matches!(&doc.prefix[0].kind, BlockKind::Code(c) if c.text.contains("let b")));
}
