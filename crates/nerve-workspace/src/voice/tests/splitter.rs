use super::*;

fn sentences(input: &str, max: usize, min: usize) -> Vec<String> {
    split(input, max, min)
}

#[test]
fn splits_sentences_and_merges_fragments() {
    assert_eq!(
        sentences(
            "This is the first sentence of the reply. Short. This is another sentence that stands alone! Is it a question?",
            MAX_CHARS,
            MIN_CHARS
        ),
        [
            "This is the first sentence of the reply.",
            "Short. This is another sentence that stands alone! Is it a question?",
        ]
    );
    assert_eq!(
        sentences(
            "Ask Dr. Smith about it, as J. Doe said earlier today. Then we are done here.",
            MAX_CHARS,
            5
        ),
        [
            "Ask Dr. Smith about it, as J. Doe said earlier today.",
            "Then we are done here.",
        ]
    );
}

#[test]
fn lines_end_chunks_and_the_first_chunk_stays_short() {
    assert_eq!(
        sentences(
            "Summary.\nThe build passed on all platforms.",
            MAX_CHARS,
            MIN_CHARS
        ),
        ["Summary.", "The build passed on all platforms."]
    );
    assert_eq!(
        sentences(
            "Read aloud runs locally. The server streams one sentence at a time. Ok.",
            MAX_CHARS,
            MIN_CHARS
        ),
        [
            "Read aloud runs locally.",
            "The server streams one sentence at a time. Ok.",
        ]
    );
    assert!(sentences("  \n \n", MAX_CHARS, MIN_CHARS).is_empty());
}

#[test]
fn caps_long_sentences_at_clauses_words_and_characters() {
    let clauses: Vec<String> = (0..12).map(|i| format!("clause number {i}")).collect();
    let text = format!("{}.", clauses.join(", "));
    let parts = sentences(&text, 60, MIN_CHARS);
    assert!(parts.len() > 2);
    assert!(parts.iter().all(|part| part.len() <= 60));

    let words = "word ".repeat(100);
    let parts = sentences(words.trim(), 50, MIN_CHARS);
    assert!(parts.iter().all(|part| part.len() <= 50));
    assert_eq!(parts.join(" "), words.trim());

    let emoji = "😀".repeat(500);
    let cut = sentences(&emoji, 281, MIN_CHARS);
    assert_eq!(cut.concat(), emoji);
    assert!(cut.iter().all(|chunk| length(chunk) <= 281));
}

#[test]
fn spans_point_at_each_chunk_in_utf16_units() {
    let text = "Heading 😀\n\nThis is the first sentence of the reply.   Short.\nThis is another sentence that stands alone! Is it a question?";
    let units: Vec<u16> = text.encode_utf16().collect();
    let spans = spans(text, MAX_CHARS, 5);
    for span in &spans {
        let original = String::from_utf16_lossy(&units[span.start..span.end]);
        let collapsed: Vec<&str> = original.split_whitespace().collect();
        assert_eq!(collapsed.join(" "), span.text);
    }
    assert_eq!(spans.first().map(|span| span.start), Some(0));
    assert_eq!(spans.last().map(|span| span.end), Some(units.len()));
}
