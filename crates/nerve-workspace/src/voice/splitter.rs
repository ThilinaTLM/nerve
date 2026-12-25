//! Splits plain speakable text into chunks that are synthesized and streamed one by
//! one. Lengths and offsets count UTF-16 code units, as the client's strings do.

use std::sync::LazyLock;

use nerve_compat::text;
use regex::Regex;

const MAX_CHARS: usize = 280;
const MIN_CHARS: usize = 30;
/// The first chunk decides when audio starts, so it stays short: it only takes in the
/// next sentence of its line when it is a fragment such as "8.".
const FIRST_CHUNK_MIN_CHARS: usize = 12;

const ABBREVIATIONS: [&str; 14] = [
    "mr", "mrs", "ms", "dr", "prof", "sr", "jr", "st", "vs", "etc", "e.g", "i.e", "no", "fig",
];

/// JavaScript's `\s`.
const SPACE: &str = r"[\t\n\x0B\x0C\r \u{A0}\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}]";

#[allow(clippy::expect_used)]
fn pattern(source: &str) -> Regex {
    Regex::new(&source.replace(r"\s", SPACE)).expect("a valid pattern")
}

/// Ends a sentence: terminal punctuation, optional closing quote or bracket, whitespace.
static BOUNDARY: LazyLock<Regex> = LazyLock::new(|| pattern(r#"[.!?…]+["'”’)\]]*\s+"#));
static CLAUSE: LazyLock<Regex> = LazyLock::new(|| pattern(r"[;:—–]\s+"));
static COMMA: LazyLock<Regex> = LazyLock::new(|| pattern(r",\s+"));
static LAST_WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"([\p{L}.]+)\.$"));
static LETTER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\p{L}$"));

/// A chunk and the `[start, end)` range of the original text it was cut from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SentenceSpan {
    pub text: String,
    pub start: usize,
    pub end: usize,
}

fn length(value: &str) -> usize {
    value.encode_utf16().count()
}

pub fn split_sentence_spans(input: &str) -> Vec<SentenceSpan> {
    spans(input, MAX_CHARS, MIN_CHARS)
}

fn spans(input: &str, max: usize, min: usize) -> Vec<SentenceSpan> {
    let mut rest = input.chars().peekable();
    let mut cursor = 0;
    let skip_space = |rest: &mut std::iter::Peekable<std::str::Chars>, cursor: &mut usize| {
        while let Some(c) = rest.next_if(|c| text::is_whitespace(*c)) {
            *cursor += c.len_utf16();
        }
    };
    let mut spans = Vec::new();
    for chunk in split(input, max, min) {
        skip_space(&mut rest, &mut cursor);
        let start = cursor;
        for c in chunk.chars() {
            if text::is_whitespace(c) {
                // One space in a chunk stands for a whole run of whitespace.
                skip_space(&mut rest, &mut cursor);
            } else if let Some(original) = rest.next() {
                cursor += original.len_utf16();
            }
        }
        spans.push(SentenceSpan {
            text: chunk,
            start,
            end: cursor,
        });
    }
    spans
}

fn split(input: &str, max: usize, min: usize) -> Vec<String> {
    let min = min.min(max);
    // Short fragments merge only within their line: a line is a heading, list item or
    // block summary, and a chunk spanning two would be highlighted (and timed) as one.
    let mut chunks = Vec::new();
    for paragraph in input.split('\n') {
        let words: Vec<&str> = paragraph
            .split(text::is_whitespace)
            .filter(|word| !word.is_empty())
            .collect();
        if words.is_empty() {
            continue;
        }
        let pieces = split_paragraph(&words.join(" "))
            .iter()
            .flat_map(|sentence| cap_length(sentence, max))
            .collect();
        let first = chunks.is_empty();
        chunks.extend(merge_short(pieces, min, max, first));
    }
    chunks
}

fn split_paragraph(paragraph: &str) -> Vec<String> {
    let mut sentences = Vec::new();
    let mut start = 0;
    for found in BOUNDARY.find_iter(paragraph) {
        let candidate = &paragraph[start..found.start() + text::trim_end(found.as_str()).len()];
        if ends_with_abbreviation(candidate, found.as_str()) {
            continue;
        }
        sentences.push(text::trim(candidate).to_owned());
        start = found.end();
    }
    let rest = text::trim(&paragraph[start..]);
    if !rest.is_empty() {
        sentences.push(rest.to_owned());
    }
    sentences
}

fn ends_with_abbreviation(candidate: &str, boundary: &str) -> bool {
    if !boundary.starts_with('.') || text::trim_end(boundary) != "." {
        return false;
    }
    let Some(word) = LAST_WORD.captures(candidate).and_then(|found| found.get(1)) else {
        return false;
    };
    let word = text::to_lower_case(word.as_str());
    // A single capital initial such as "J. Smith" counts too.
    ABBREVIATIONS.contains(&word.as_str()) || LETTER.is_match(&word)
}

fn cap_length(sentence: &str, max: usize) -> Vec<String> {
    if length(sentence) <= max {
        return vec![sentence.to_owned()];
    }
    for separator in [&CLAUSE, &COMMA] {
        let parts = split_at(sentence, separator);
        if parts.len() > 1 {
            return pack_parts(&parts, max);
        }
    }
    let words: Vec<String> = sentence.split(' ').map(str::to_owned).collect();
    if words.len() == 1 {
        return hard_cut(sentence, max);
    }
    pack_parts(&words, max)
}

/// Cuts an unbreakable run (URL, hash, base64) at the cap, keeping characters whole.
fn hard_cut(run: &str, max: usize) -> Vec<String> {
    let size = max.max(1);
    let mut out = Vec::new();
    let mut current = String::new();
    let mut used = 0;
    for c in run.chars() {
        if used + c.len_utf16() > size && !current.is_empty() {
            out.push(std::mem::take(&mut current));
            used = 0;
        }
        used += c.len_utf16();
        current.push(c);
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

fn split_at(sentence: &str, separator: &Regex) -> Vec<String> {
    let mut parts = Vec::new();
    let mut start = 0;
    for found in separator.find_iter(sentence) {
        let end = found.start() + text::trim_end(found.as_str()).len();
        parts.push(sentence[start..end].to_owned());
        start = found.end();
    }
    parts.push(sentence[start..].to_owned());
    parts.retain(|part| !part.is_empty());
    parts
}

/// Greedily joins parts up to `max`; parts that are still too long are split further.
fn pack_parts(parts: &[String], max: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for part in parts {
        if length(part) > max {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            out.extend(cap_length(part, max));
            continue;
        }
        if !current.is_empty() && length(&current) + 1 + length(part) > max {
            out.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(part);
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

fn merge_short(pieces: Vec<String>, min: usize, max: usize, first: bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for piece in pieces {
        let only = first && out.len() == 1;
        if let Some(last) = out.last_mut() {
            let (before, size) = (length(last), length(&piece));
            let too_short = if only {
                before < min.min(FIRST_CHUNK_MIN_CHARS)
            } else {
                before < min || size < min
            };
            if too_short && before + 1 + size <= max {
                last.push(' ');
                last.push_str(&piece);
                continue;
            }
        }
        out.push(piece);
    }
    out
}

#[cfg(test)]
#[path = "tests/splitter.rs"]
mod tests;
