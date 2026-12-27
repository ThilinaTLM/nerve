//! Long readings in several synthesize requests, and skipping between
//! paragraphs (the web's `reading-pieces.ts`).

use std::collections::HashSet;
use std::ops::Range;
use std::sync::LazyLock;

use nerve_client::SPEECH_TEXT_MAX_CHARS;
use regex::Regex;

use super::speakable::{Reading, Segment};

/// One synthesize request. The ranges of `segments` are rebased to `text`, so
/// the marks the daemon sends for the piece map straight onto them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    pub segments: Vec<Segment>,
}

/// Target sizes in UTF-16 units, as the daemon counts.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// The first piece is small so audio starts quickly.
    pub first: usize,
    /// The pieces after it.
    pub rest: usize,
}

pub const LIMITS: Limits = Limits {
    first: 400,
    rest: 2200,
};

/// A stretch of the text that is kept whole: a sentence, or a line.
#[derive(Clone)]
struct Unit {
    range: Range<usize>,
    segment: Option<Segment>,
}

/// Where a reading of a document starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// At a top-level block.
    Block(usize),
    /// At the sentence at this byte of the Markdown source, or the next one
    /// that is read.
    Source(usize),
}

impl Start {
    fn reached(self, segment: &Segment) -> bool {
        match self {
            Self::Block(block) => segment.block >= block,
            Self::Source(at) => segment.source.end >= at,
        }
    }
}

/// Units in groups that stay together when they fit: one group per top-level
/// block, or one per line of plain text.
fn groups(reading: &Reading, start: Start) -> Vec<Vec<Unit>> {
    let text = &reading.text;
    if reading.segments.is_empty() {
        return text
            .split_inclusive('\n')
            .scan(0, |at, line| {
                let start = *at;
                *at += line.len();
                Some(start..start + line.trim_end_matches('\n').len())
            })
            .filter(|range| !text[range.clone()].trim().is_empty())
            .map(|range| {
                vec![Unit {
                    range,
                    segment: None,
                }]
            })
            .collect();
    }
    reading
        .segments
        .iter()
        .skip_while(|s| !start.reached(s))
        .collect::<Vec<_>>()
        .chunk_by(|a, b| a.block == b.block)
        .map(|block| {
            block
                .iter()
                .map(|s| Unit {
                    range: s.range.clone(),
                    segment: Some((*s).clone()),
                })
                .collect()
        })
        .collect()
}

fn units16(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

static SENTENCE_END: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"[.!?\u{3002}\u{ff01}\u{ff1f}\u{2026}]["'\u{201d})\]]*\s+"#).expect("a pattern")
});

/// Where to cut `text` so the head is at most `max` UTF-16 units: after a
/// sentence, else after a word, else after a character.
fn cut_point(text: &str, max: usize) -> usize {
    let mut size = 0;
    let Some(limit) = text.char_indices().find_map(|(at, c)| {
        size += c.len_utf16();
        (size > max).then_some(at)
    }) else {
        return text.len();
    };
    let window = &text[..limit];
    if let Some(sentence) = SENTENCE_END.find_iter(window).last() {
        return sentence.end();
    }
    match window.char_indices().rfind(|(_, c)| c.is_whitespace()) {
        Some((at, space)) if at > 0 => at + space.len_utf8(),
        _ => limit,
    }
}

/// Cuts a unit over the request limit into several, each with its share of
/// the segment.
fn cap(text: &str, unit: Unit, max: usize) -> Vec<Unit> {
    let mut out = Vec::new();
    let mut at = unit.range.start;
    while at < unit.range.end {
        let end = at + cut_point(&text[at..unit.range.end], max);
        out.push(Unit {
            range: at..end,
            segment: unit.segment.clone().map(|s| Segment {
                range: at..end,
                ..s
            }),
        });
        at = end;
    }
    out
}

/// Splits a reading, from `start` on, into pieces at block boundaries.
/// A block longer than a piece is cut between its sentences, never inside one;
/// only a sentence over the daemon's request limit is cut itself.
pub fn split(reading: &Reading, start: Start, limits: Limits) -> Vec<Piece> {
    let text = &reading.text;
    let mut pieces: Vec<Piece> = Vec::new();
    let mut current: Vec<Unit> = Vec::new();
    let size = |from: &[Unit], more: &[Unit]| {
        let first = from.first().or(more.first());
        let last = more.last().or(from.last());
        match (first, last) {
            (Some(a), Some(b)) => units16(&text[a.range.start..b.range.end]),
            _ => 0,
        }
    };
    let flush = |current: &mut Vec<Unit>, pieces: &mut Vec<Piece>| {
        let (Some(first), Some(last)) = (current.first(), current.last()) else {
            return;
        };
        let (start, end) = (first.range.start, last.range.end);
        pieces.push(Piece {
            text: text[start..end].to_string(),
            segments: current
                .drain(..)
                .filter_map(|u| u.segment)
                .map(|s| Segment {
                    range: s.range.start - start..s.range.end - start,
                    ..s
                })
                .collect(),
        });
    };
    let limit = |pieces: &[Piece]| {
        let limit = if pieces.is_empty() {
            limits.first
        } else {
            limits.rest
        };
        limit.min(SPEECH_TEXT_MAX_CHARS)
    };
    for group in groups(reading, start) {
        let group: Vec<Unit> = group
            .into_iter()
            .flat_map(|unit| cap(text, unit, SPEECH_TEXT_MAX_CHARS))
            .collect();
        if size(&current, &group) > limit(&pieces) {
            flush(&mut current, &mut pieces);
        }
        if size(&[], &group) <= limit(&pieces) {
            current.extend(group);
            continue;
        }
        for unit in group {
            if size(&current, std::slice::from_ref(&unit)) > limit(&pieces) {
                flush(&mut current, &mut pieces);
            }
            current.push(unit);
        }
    }
    flush(&mut current, &mut pieces);
    pieces
}

/// After this long into a block, "previous" restarts it instead of leaving it.
const RESTART_BLOCK_AFTER_SECONDS: f64 = 2.;

/// The block a skip goes to; `None` when there is nowhere to go (forward from
/// the last paragraph). Skips move between paragraphs: a heading and the block
/// after it are one unit, which starts at its heading so the section title is
/// heard. Back restarts the current block when the reader is well into it.
pub fn skip_target(
    reading: &Reading,
    current: usize,
    forward: bool,
    elapsed_seconds: f64,
) -> Option<usize> {
    let headings: HashSet<usize> = reading.headings.iter().copied().collect();
    let mut blocks: Vec<usize> = reading.segments.iter().map(|s| s.block).collect();
    blocks.dedup();
    // (where it starts, its paragraph)
    let mut units: Vec<(usize, usize)> = Vec::new();
    let mut heading = None;
    for block in blocks {
        if headings.contains(&block) {
            heading.get_or_insert(block);
        } else {
            units.push((heading.take().unwrap_or(block), block));
        }
    }
    let first = units.first()?.0;
    let index = units.iter().rposition(|(start, _)| *start <= current);
    if forward {
        return units.get(index.map_or(0, |i| i + 1)).map(|u| u.0);
    }
    let Some(index) = index else {
        return Some(first);
    };
    if elapsed_seconds > RESTART_BLOCK_AFTER_SECONDS {
        return Some(current);
    }
    // A trailing heading with no paragraph after it belongs to the last unit.
    if current > units[index].1 {
        return Some(units[index].0);
    }
    Some(units[index.saturating_sub(1)].0)
}

#[cfg(test)]
#[path = "tests/pieces.rs"]
mod tests;
