//! Word-level highlights inside changed lines: the removed and added lines
//! of a change block are paired by position and diffed by character, so the
//! parts that really changed stand out from the rest of the line. GPUI-free.

use std::collections::HashMap;
use std::ops::Range;

use gpui::{Hsla, TextRun};
use similar::{ChangeTag, TextDiff};

use super::model::{Line, LineKind};

/// Lines at or over this many characters get no word diff.
pub const MAX_WORD_CHARS: usize = 1000;
/// Pairs that share less than this ratio read as replaced lines, not edits.
const MIN_RATIO: f32 = 0.4;

/// The changed byte ranges of two paired lines: `(in old, in new)`.
pub fn word_ranges(old: &str, new: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    if old.chars().count() >= MAX_WORD_CHARS || new.chars().count() >= MAX_WORD_CHARS {
        return Default::default();
    }
    let diff = TextDiff::from_chars(old, new);
    if diff.ratio() < MIN_RATIO {
        return Default::default();
    }
    let (mut a, mut b) = (Vec::new(), Vec::new());
    let (mut old_at, mut new_at) = (0, 0);
    for change in diff.iter_all_changes() {
        let len = change.value().len();
        match change.tag() {
            ChangeTag::Equal => {
                old_at += len;
                new_at += len;
            }
            ChangeTag::Delete => {
                push(&mut a, old_at..old_at + len);
                old_at += len;
            }
            ChangeTag::Insert => {
                push(&mut b, new_at..new_at + len);
                new_at += len;
            }
        }
    }
    (a, b)
}

fn push(ranges: &mut Vec<Range<usize>>, range: Range<usize>) {
    match ranges.last_mut() {
        Some(last) if last.end == range.start => last.end = range.end,
        _ => ranges.push(range),
    }
}

/// Word ranges per line index of `lines`, for the removed/added lines that
/// pair up inside each change block (`k`-th removed with `k`-th added).
pub fn pair_words(
    lines: &[Line],
    original: &str,
    modified: &str,
) -> HashMap<usize, Vec<Range<usize>>> {
    let mut out = HashMap::new();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].kind == LineKind::Context {
            i += 1;
            continue;
        }
        let start = i;
        while i < lines.len() && lines[i].kind != LineKind::Context {
            i += 1;
        }
        let of = |kind| {
            (start..i)
                .filter(|&j| lines[j].kind == kind)
                .collect::<Vec<_>>()
        };
        let (removed, added) = (of(LineKind::Removed), of(LineKind::Added));
        for (&r, &a) in removed.iter().zip(&added) {
            let (old, new) = (
                &original[lines[r].range.clone()],
                &modified[lines[a].range.clone()],
            );
            let (old_words, new_words) = word_ranges(old, new);
            if !old_words.is_empty() {
                out.insert(r, old_words);
            }
            if !new_words.is_empty() {
                out.insert(a, new_words);
            }
        }
    }
    out
}

/// `runs` with `background` under the parts of the text inside `ranges`
/// (sorted, disjoint), splitting runs where a range starts or ends.
pub fn with_background(
    runs: Vec<TextRun>,
    ranges: &[Range<usize>],
    background: Hsla,
) -> Vec<TextRun> {
    if ranges.is_empty() {
        return runs;
    }
    let mut out = Vec::with_capacity(runs.len() + ranges.len() * 2);
    let mut at = 0;
    for run in runs {
        let end = at + run.len;
        let mut cut = at;
        while cut < end {
            let inside = ranges.iter().find(|r| r.end > cut && r.start < end);
            let (len, marked) = match inside {
                Some(r) if r.start <= cut => (r.end.min(end) - cut, true),
                Some(r) => (r.start - cut, false),
                None => (end - cut, false),
            };
            out.push(TextRun {
                len,
                background_color: marked.then_some(background),
                ..run.clone()
            });
            cut += len;
        }
        at = end;
    }
    out
}

/// Byte ranges of the case-insensitive (ASCII) occurrences of `needle_lower`
/// (already lowercased) in `text`.
pub fn find_ranges(text: &str, needle_lower: &str) -> Vec<Range<usize>> {
    if needle_lower.is_empty() {
        return Vec::new();
    }
    let hay = text.to_ascii_lowercase();
    hay.match_indices(needle_lower)
        .map(|(at, m)| at..at + m.len())
        .collect()
}

#[cfg(test)]
#[path = "tests/words.rs"]
mod tests;
