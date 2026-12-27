//! Rule-based correction of a local model's transcript with the user's vocabulary.
//!
//! - A run of 1–4 words separated only by spaces is compared with each term, ignoring
//!   case, spaces and punctuation.
//! - A single spoken word must match the term exactly after that normalization.
//! - Near misses are only for a window of 2+ words: an edit distance that grows with
//!   the term's length (none up to 4 letters, 1 up to 9, then 2), same first letter.
//! - Two different terms equally close to the same words: no change.
//! - A single word that differs from its term only in case is left alone.

use std::sync::LazyLock;

use nerve_compat::text;
use regex::Regex;

const MAX_WINDOW_WORDS: usize = 4;

static WORD: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"[\p{L}\p{N}]+(?:['’-][\p{L}\p{N}]+)*").ok());
static NOT_WORD: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}]+").ok());

struct Term {
    text: String,
    /// The normalized form, in UTF-16 units.
    key: Vec<u16>,
}

struct Word {
    start: usize,
    end: usize,
    key: Vec<u16>,
}

struct Match<'a> {
    term: &'a Term,
    count: usize,
    distance: usize,
}

fn normalize(value: &str) -> Vec<u16> {
    let lower = text::to_lower_case(value);
    match NOT_WORD.as_ref() {
        Some(separator) => separator.replace_all(&lower, "").encode_utf16().collect(),
        None => Vec::new(),
    }
}

fn allowed_edits(length: usize) -> usize {
    match length {
        0..5 => 0,
        5..10 => 1,
        _ => 2,
    }
}

/// Levenshtein distance, or `limit + 1` when it is larger than `limit`.
fn edit_distance(a: &[u16], b: &[u16], limit: usize) -> usize {
    if a.len().abs_diff(b.len()) > limit {
        return limit + 1;
    }
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (row, left) in a.iter().enumerate() {
        let mut current = vec![row + 1];
        let mut best = row + 1;
        for (column, right) in b.iter().enumerate() {
            let value = (previous[column + 1] + 1)
                .min(current[column] + 1)
                .min(previous[column] + usize::from(left != right));
            current.push(value);
            best = best.min(value);
        }
        if best > limit {
            return limit + 1;
        }
        previous = current;
    }
    previous[b.len()]
}

fn best_match<'a>(
    source: &str,
    words: &[Word],
    index: usize,
    terms: &'a [Term],
) -> Option<Match<'a>> {
    let mut best: Option<Match<'a>> = None;
    let mut tied = false;
    let mut joined: Vec<u16> = Vec::new();
    for count in 1..=MAX_WINDOW_WORDS {
        let Some(word) = words.get(index + count - 1) else {
            break;
        };
        if count > 1 {
            let gap = &source[words[index + count - 2].end..word.start];
            if gap.is_empty() || gap.bytes().any(|byte| byte != b' ') {
                break;
            }
        }
        joined.extend_from_slice(&word.key);
        let surface = &source[words[index].start..word.end];
        // Words that already spell one of the terms are left as they are.
        if terms.iter().any(|term| term.text == surface) {
            continue;
        }
        for term in terms {
            let limit = allowed_edits(term.key.len());
            let distance = edit_distance(&joined, &term.key, limit);
            if distance > limit
                || (distance > 0 && (count == 1 || joined.first() != term.key.first()))
            {
                continue;
            }
            // One word that differs only in case is how people write it, not an error.
            if count == 1
                && distance == 0
                && text::to_lower_case(surface) == text::to_lower_case(&term.text)
            {
                continue;
            }
            let found = Match {
                term,
                count,
                distance,
            };
            match &best {
                Some(current) if distance > current.distance => {}
                Some(current) if distance == current.distance => {
                    if term.text != current.term.text {
                        tied = true;
                    } else if count > current.count {
                        best = Some(found);
                    }
                }
                _ => {
                    best = Some(found);
                    tied = false;
                }
            }
        }
    }
    best.filter(|_| !tied)
}

pub fn correct_vocabulary(source: &str, vocabulary: &[String]) -> String {
    let mut terms: Vec<Term> = Vec::new();
    for raw in vocabulary {
        let term = text::trim(raw);
        let key = normalize(term);
        if key.len() >= 3 && !terms.iter().any(|known| known.text == term) {
            terms.push(Term {
                text: term.to_owned(),
                key,
            });
        }
    }
    let Some(pattern) = WORD.as_ref().filter(|_| !terms.is_empty()) else {
        return source.to_owned();
    };
    let words: Vec<_> = pattern
        .find_iter(source)
        .map(|found| Word {
            start: found.start(),
            end: found.end(),
            key: normalize(found.as_str()),
        })
        .collect();
    let mut result = String::new();
    let mut cursor = 0;
    let mut index = 0;
    while index < words.len() {
        let Some(found) = best_match(source, &words, index, &terms) else {
            index += 1;
            continue;
        };
        result.push_str(&source[cursor..words[index].start]);
        result.push_str(&found.term.text);
        cursor = words[index + found.count - 1].end;
        index += found.count;
    }
    result.push_str(&source[cursor..]);
    result
}

#[cfg(test)]
#[path = "tests/vocabulary.rs"]
mod tests;
