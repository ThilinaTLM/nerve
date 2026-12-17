use super::*;

#[test]
fn parses_blocks_and_inline_spans() {
    let blocks = parse(
        "# Title\n\nSome **bold** and `code`.\n\n- one\n- two\n\n```rust\nfn main() {}\n```\n",
    );
    assert!(matches!(&blocks[0], Block::Heading(1, inline) if inline.text == "Title"));
    let Block::Paragraph(p) = &blocks[1] else {
        panic!("{:?}", blocks[1])
    };
    assert_eq!(p.text, "Some bold and code.");
    assert_eq!(p.spans, vec![(5..9, Span::Strong), (14..18, Span::Code)]);
    assert!(
        matches!(&blocks[2], Block::ListItem { marker, content, .. } if marker == "•" && content.text == "one")
    );
    assert!(matches!(&blocks[4], Block::Code(code) if code == "fn main() {}"));
}

#[test]
fn numbers_ordered_lists() {
    let blocks = parse("3. a\n4. b\n");
    assert!(matches!(&blocks[0], Block::ListItem { marker, .. } if marker == "3."));
    assert!(matches!(&blocks[1], Block::ListItem { marker, .. } if marker == "4."));
}
