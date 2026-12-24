//! Text boundaries shared by editable and read-only text: the word at an
//! offset and the line around it. Offsets are UTF-8 byte offsets.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

/// The word (or the run of spaces or punctuation) containing `offset`; empty
/// at `offset` when the text is empty.
pub fn word_range_at(text: &str, offset: usize) -> Range<usize> {
    for (start, word) in text.split_word_bound_indices() {
        let end = start + word.len();
        if offset >= start && offset < end || offset == end && end == text.len() {
            return start..end;
        }
    }
    offset..offset
}

/// The sentence containing `offset`, without the space after it. A sentence
/// ends with its line at the latest.
pub fn sentence_range_at(text: &str, offset: usize) -> Range<usize> {
    let line = line_start(text, offset)..line_end(text, offset);
    let mut found = line.start..line.start;
    for (start, sentence) in text[line.clone()].split_sentence_bound_indices() {
        let start = line.start + start;
        if start > offset {
            break;
        }
        found = start..start + sentence.trim_end().len();
    }
    found
}

/// Where the line containing `offset` starts.
pub fn line_start(text: &str, offset: usize) -> usize {
    text[..offset].rfind('\n').map(|ix| ix + 1).unwrap_or(0)
}

/// Where the line containing `offset` ends (before its `\n`).
pub fn line_end(text: &str, offset: usize) -> usize {
    text[offset..]
        .find('\n')
        .map(|ix| offset + ix)
        .unwrap_or(text.len())
}

#[cfg(test)]
#[path = "tests/text_units.rs"]
mod tests;
