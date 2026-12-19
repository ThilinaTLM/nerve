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
