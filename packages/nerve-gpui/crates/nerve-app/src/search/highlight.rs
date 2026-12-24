//! What the daemon's searches matched, as byte ranges to highlight. The
//! daemon counts in UTF-16 units, like JavaScript strings.

use std::ops::Range;

/// The byte ranges of UTF-16 `[start, end)` offsets into `text`: clamped,
/// sorted, and joined where they touch.
pub fn byte_ranges(
    text: &str,
    utf16: impl IntoIterator<Item = (usize, usize)>,
) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = utf16
        .into_iter()
        .map(|(start, end)| byte_offset(text, start)..byte_offset(text, end))
        .filter(|range| range.start < range.end)
        .collect();
    found.sort_by_key(|range| (range.start, range.end));
    let mut ranges: Vec<Range<usize>> = Vec::with_capacity(found.len());
    for range in found {
        match ranges.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => ranges.push(range),
        }
    }
    ranges
}

/// The first character boundary at or after the UTF-16 offset.
fn byte_offset(text: &str, utf16: usize) -> usize {
    let mut units = 0;
    for (at, ch) in text.char_indices() {
        if units >= utf16 {
            return at;
        }
        units += ch.len_utf16();
    }
    text.len()
}

/// `ranges` split at byte `at`: what lies before it, and what lies after it
/// counted from there.
pub fn split_ranges(ranges: &[Range<usize>], at: usize) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    let before = ranges
        .iter()
        .map(|r| r.start.min(at)..r.end.min(at))
        .filter(|r| r.start < r.end)
        .collect();
    let after = ranges
        .iter()
        .map(|r| r.start.max(at) - at..r.end.max(at) - at)
        .filter(|r| r.start < r.end)
        .collect();
    (before, after)
}

#[cfg(test)]
#[path = "tests/highlight.rs"]
mod tests;
