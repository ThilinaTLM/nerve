use super::*;

#[test]
fn a_sentence_ends_at_its_punctuation_or_its_line() {
    let text = "One two. Is it?  Yes\nnext line";
    let at = |offset| &text[sentence_range_at(text, offset)];
    assert_eq!(at(0), "One two.");
    // The space after a sentence belongs to it, but is not selected.
    assert_eq!(at(8), "One two.");
    assert_eq!(at(9), "Is it?");
    assert_eq!(at(20), "Yes");
    assert_eq!(at(21), "next line");
    assert_eq!(at(text.len()), "next line");
    assert_eq!(sentence_range_at("a\n\nb", 2), 2..2);
}
