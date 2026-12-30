use super::*;

fn kinds(source: &str) -> Vec<BlockKind> {
    parse(source, 0).into_iter().map(|b| b.kind).collect()
}

fn text(inline: &Inline) -> &str {
    &inline.text
}

fn style_at(inline: &Inline, offset: usize) -> Style {
    let mut at = 0;
    for segment in &inline.segments {
        if offset < at + segment.len {
            return segment.style;
        }
        at += segment.len;
    }
    Style::default()
}

#[test]
fn parses_blocks_and_inline_styles() {
    let blocks = kinds("# Title\n\nSome **bold** and `code`.\n\n```rust\nfn main() {}\n```\n");
    assert!(matches!(&blocks[0], BlockKind::Heading(1, i) if text(i) == "Title"));
    let BlockKind::Paragraph(p) = &blocks[1] else {
        panic!("{:?}", blocks[1])
    };
    assert_eq!(text(p), "Some bold and code.");
    assert!(style_at(p, 5).has(Style::STRONG));
    assert!(style_at(p, 14).has(Style::CODE));
    assert_eq!(style_at(p, 0), Style::default());
    assert!(
        matches!(&blocks[2], BlockKind::Code(c) if c.text == "fn main() {}" && c.lang.as_deref() == Some("rust"))
    );
}

#[test]
fn segments_cover_the_text_and_combine_nested_styles() {
    let BlockKind::Paragraph(p) = &kinds("a ***both*** [**linked**](https://x.test)")[0] else {
        panic!()
    };
    assert_eq!(
        p.segments.iter().map(|s| s.len).sum::<usize>(),
        p.text.len()
    );
    assert!(style_at(p, 2).has(Style::STRONG | Style::EMPHASIS));
    let link = &p.links[0];
    assert_eq!(&p.text[link.range.clone()], "linked");
    assert_eq!(link.href, "https://x.test");
    assert!(style_at(p, link.range.start).has(Style::STRONG | Style::LINK));
}

#[test]
fn parses_nested_lists_and_tasks() {
    let blocks = kinds("3. a\n4. b\n   - x\n   - y\n\n- [x] done\n- [ ] open\n");
    let BlockKind::List { start, items } = &blocks[0] else {
        panic!()
    };
    assert_eq!(*start, Some(3));
    assert_eq!(items.len(), 2);
    assert!(matches!(&items[1].blocks[1].kind, BlockKind::List { items, .. } if items.len() == 2));
    let BlockKind::List { items, .. } = &blocks[1] else {
        panic!()
    };
    assert_eq!(items[0].checked, Some(true));
    assert_eq!(items[1].checked, Some(false));
    // A tight item's text becomes a paragraph.
    assert!(matches!(&items[0].blocks[0].kind, BlockKind::Paragraph(p) if text(p) == "done"));
}

#[test]
fn parses_nested_quotes_rules_and_breaks() {
    let blocks = kinds("> a\n>\n> > b\n\n---\n\nx  \ny\n");
    let BlockKind::Quote(inner) = &blocks[0] else {
        panic!()
    };
    assert!(matches!(&inner[1].kind, BlockKind::Quote(_)));
    assert!(matches!(blocks[1], BlockKind::Rule));
    assert!(matches!(&blocks[2], BlockKind::Paragraph(p) if text(p) == "x\ny"));
}

#[test]
fn parses_tables_with_alignment() {
    let blocks = kinds("| a | b |\n| :-- | --: |\n| 1 | **2** |\n| 3 | 4 |\n");
    let BlockKind::Table(t) = &blocks[0] else {
        panic!("{:?}", blocks[0])
    };
    assert_eq!(t.aligns, [Align::Left, Align::Right]);
    assert_eq!(text(&t.header[1]), "b");
    assert_eq!(t.rows.len(), 2);
    assert_eq!(text(&t.rows[0][1]), "2");
}

#[test]
fn images_show_their_alt_text() {
    let BlockKind::Paragraph(p) = &kinds("![A shot](https://x.test/a.png)")[0] else {
        panic!()
    };
    assert_eq!(text(p), "A shot");
    assert!(style_at(p, 0).has(Style::IMAGE));
}

#[test]
fn autolinks_become_links() {
    let BlockKind::Paragraph(p) = &kinds("see <https://nerve.test>")[0] else {
        panic!()
    };
    assert_eq!(p.links[0].href, "https://nerve.test");
}

#[test]
fn block_ranges_are_offset_by_the_base() {
    let source = "one\n\ntwo\n";
    let blocks = parse(&source[5..], 5);
    assert_eq!(blocks[0].range, 5..9);
    assert_eq!(&source[blocks[0].range.clone()], "two\n");
}

#[test]
fn unclosed_fence_keeps_its_text() {
    let blocks = kinds("```rust\nlet x");
    assert!(matches!(&blocks[0], BlockKind::Code(c) if c.text == "let x"));
}

#[test]
fn leaves_out_raw_html_except_images() {
    let blocks = kinds(
        "<!-- template -->\n\n<details>\n<summary>Log</summary>\n\nKept **body**.\n\n</details>\n\n<p align=\"center\">gone<img src=\"x.png\" alt=\"Shot\"></p>\n\na <b>bold</b> word<br>next",
    );
    let texts: Vec<_> = blocks
        .iter()
        .map(|block| match block {
            BlockKind::Paragraph(inline) => text(inline),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(texts, ["Kept body.", "Shot", "a bold word\nnext"]);
}

#[test]
fn html_images_are_images_at_their_source() {
    let source = "> <p><a href=\"https://x.test\">\n> <img src=\"a.png\"\n>   alt=\"One\">\n> </a>\n> <img src=\"b.png\">\n";
    let blocks = kinds(source);
    let BlockKind::Quote(blocks) = &blocks[0] else {
        panic!("{blocks:?}")
    };
    let BlockKind::Paragraph(p) = &blocks[0].kind else {
        panic!("{blocks:?}")
    };
    assert_eq!(text(p), "One image");
    let images: Vec<_> = p
        .images
        .iter()
        .map(|i| (i.src.as_str(), i.has_alt))
        .collect();
    assert_eq!(images, [("a.png", true), ("b.png", false)]);
    assert_eq!((p.links.len(), p.links[0].range.clone()), (1, 0..3));
    assert_eq!(p.map.to_source(0), source.find("<img").unwrap());
    assert_eq!(p.map.to_source(4), source.rfind("<img").unwrap());
}

#[test]
fn inline_html_images_stay_in_the_text() {
    let BlockKind::Paragraph(p) = &kinds("see <img src='a.png' alt='it'> and `<img src=b>`")[0]
    else {
        panic!()
    };
    assert_eq!(text(p), "see it and <img src=b>");
    assert_eq!(p.images.len(), 1);
}
