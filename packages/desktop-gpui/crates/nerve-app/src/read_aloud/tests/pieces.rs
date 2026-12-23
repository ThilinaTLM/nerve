use super::*;
use crate::markdown::MarkdownDoc;

fn reading(markdown: &str) -> Reading {
    Reading::of(MarkdownDoc::new(markdown, false).blocks())
}

fn long() -> Reading {
    let paragraphs: Vec<String> = (0..12)
        .map(|n| format!("P{n} {}.", "word ".repeat(120).trim()))
        .collect();
    reading(&paragraphs.join("\n\n"))
}

#[test]
fn a_small_first_piece_then_whole_blocks() {
    let reading = long();
    let pieces = split(&reading, Start::Block(0), LIMITS);
    assert!(pieces.len() > 2);
    assert!(pieces[0].text.len() <= 700);
    assert!(pieces[1..].iter().all(|p| p.text.len() <= 2200));
    let blocks: Vec<usize> = pieces
        .iter()
        .flat_map(|p| p.segments.iter().map(|s| s.block))
        .collect();
    assert_eq!(blocks, (0..12).collect::<Vec<_>>());
    for piece in &pieces {
        assert_eq!(piece.segments[0].range.start, 0);
        for s in &piece.segments {
            assert!(piece.text[s.range.clone()].starts_with(&format!("P{} ", s.block)));
        }
    }
}

#[test]
fn starts_at_a_block() {
    let reading = long();
    let pieces = split(&reading, Start::Block(5), LIMITS);
    assert!(pieces[0].text.starts_with("P5 "));
    assert_eq!(pieces.iter().map(|p| p.segments.len()).sum::<usize>(), 7);
    assert!(split(&reading, Start::Block(99), LIMITS).is_empty());
}

#[test]
fn a_huge_block_is_cut_between_sentences() {
    let sentences: Vec<String> = (0..300).map(|i| format!("Sentence {i} here.")).collect();
    let limits = Limits {
        first: 100,
        rest: 500,
    };
    let pieces = split(&reading(&sentences.join(" ")), Start::Block(0), limits);
    assert!(pieces.len() > 3);
    for piece in &pieces {
        assert!(piece.text.len() <= 520 && piece.text.ends_with('.'));
    }
}

#[test]
fn plain_text_is_split_by_lines() {
    let lines: Vec<String> = (0..10).map(|i| format!("Line {i}.")).collect();
    let text = lines.join("\n");
    let limits = Limits {
        first: 20,
        rest: 30,
    };
    let pieces = split(&Reading::plain(text.clone()), Start::Block(0), limits);
    assert!(pieces.len() > 2);
    let joined: Vec<&str> = pieces.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(joined.join("\n"), text);
}

#[test]
fn a_line_over_the_request_limit_keeps_all_its_text() {
    let emoji = "😀".repeat(SPEECH_TEXT_MAX_CHARS + 10);
    let sentence = format!("{}. ", "a".repeat(SPEECH_TEXT_MAX_CHARS / 2 - 10)).repeat(3);
    for text in [emoji, sentence.clone()] {
        let pieces = split(&Reading::plain(text.clone()), Start::Block(0), LIMITS);
        assert!(pieces.len() > 1);
        assert_eq!(
            pieces.iter().map(|p| p.text.as_str()).collect::<String>(),
            text
        );
        assert!(
            pieces
                .iter()
                .all(|p| units16(&p.text) <= SPEECH_TEXT_MAX_CHARS)
        );
        if text == sentence {
            assert!(pieces.iter().all(|p| p.text.ends_with(". ")));
        }
    }
}

fn blocks(spoken: &[usize], headings: &[usize]) -> Reading {
    Reading {
        text: String::new(),
        segments: spoken
            .iter()
            .map(|block| Segment {
                range: 0..0,
                block: *block,
                source: 0..0,
            })
            .collect(),
        headings: headings.to_vec(),
    }
}

#[test]
fn skips_between_paragraphs_starting_at_their_heading() {
    // 0 intro, 1 heading, 2 and 3 paragraphs, 4 heading, 5 paragraph
    let r = blocks(&[0, 1, 2, 3, 4, 5], &[1, 4]);
    for (current, forward, elapsed, target) in [
        (0, true, 0., Some(1)),
        (1, true, 0., Some(3)),
        (2, true, 0., Some(3)),
        (3, true, 0., Some(4)),
        (5, true, 0., None),
        (2, false, 1., Some(0)),
        (5, false, 1., Some(3)),
        (4, false, 0.5, Some(3)),
        (3, false, 1., Some(1)),
        (5, false, 5., Some(5)),
        (0, false, 0., Some(0)),
    ] {
        assert_eq!(
            skip_target(&r, current, forward, elapsed),
            target,
            "from {current}"
        );
    }
}

#[test]
fn skips_unspoken_blocks_and_trailing_headings() {
    assert_eq!(skip_target(&blocks(&[0, 2, 3], &[]), 0, true, 0.), Some(2));
    let trailing = blocks(&[0, 2, 5], &[5]);
    assert_eq!(skip_target(&trailing, 2, true, 0.), None);
    assert_eq!(skip_target(&trailing, 5, false, 0.), Some(2));
    assert_eq!(skip_target(&blocks(&[], &[]), 0, true, 0.), None);
}

#[test]
fn starts_at_a_sentence_of_the_source() {
    let source = "1. **One.** More.\n   - Two.\n2. Three.\n\nFour.";
    let reading = reading(source);
    let from = |at: usize| split(&reading, Start::Source(at), LIMITS)[0].text.clone();
    let at = |text: &str| source.find(text).unwrap();
    assert_eq!(from(at("More")), "More.\nTwo.\nThree.\nFour.");
    // Right of the end of a line is still that line.
    assert_eq!(from(at("Two.") + 4), "Two.\nThree.\nFour.");
}
