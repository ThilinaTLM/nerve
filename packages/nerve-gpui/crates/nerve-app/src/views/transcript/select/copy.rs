//! What copying a selection across rows produces: each text the range
//! touches gives its part (Markdown for what is fully selected, plain text
//! for the rest and for cards), and the parts are joined by blank lines, as the web's
//! `selectionToMarkdown` joins them.

use std::ops::Range;

use nerve_ui::selection::{Pos, SourceMap, local_range};

use crate::markdown::MarkdownDoc;

/// A selectable text of a row, as its source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub row: usize,
    pub slot: u32,
    pub text: String,
    pub kind: SourceKind,
    /// Goes on the line below the text before it, without a blank line.
    pub tight: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceKind {
    /// Copied as it is (a user's message).
    Plain,
    /// Copied as Markdown (assistant text, reasoning).
    Markdown,
    /// Text of a card: the map leads from offsets in its source to it, and
    /// only the range has room in the card.
    Shown(SourceMap, Range<usize>),
}

/// The copy text of `range` over `sources` (in row and slot order).
pub fn assemble(sources: &[Source], range: &Range<Pos>) -> String {
    let mut out = String::new();
    for source in sources {
        let Some(local) = local_range(range, source.row, source.slot) else {
            continue;
        };
        let text = &source.text;
        let part = match &source.kind {
            SourceKind::Shown(map, shown) => {
                let local = map.text_range(local);
                let end = local.end.min(shown.end);
                slice(text, local.start.max(shown.start).min(end)..end).to_string()
            }
            SourceKind::Plain => slice(text, local).to_string(),
            SourceKind::Markdown => {
                let end = floor_boundary(text, local.end.min(text.len()));
                let start = floor_boundary(text, local.start.min(end));
                MarkdownDoc::new(text, false).selected_text(start..end)
            }
        };
        if part.trim().is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push_str(if source.tight { "\n" } else { "\n\n" });
        }
        out.push_str(&part);
    }
    trim_blank_lines(&out)
}

/// The part of `text` in `range`, clamped to it.
fn slice(text: &str, range: Range<usize>) -> &str {
    let end = floor_boundary(text, range.end.min(text.len()));
    &text[floor_boundary(text, range.start.min(end))..end]
}

fn floor_boundary(text: &str, mut at: usize) -> usize {
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// `trimBlankLines`: no trailing spaces, no blank lines at the ends, and
/// never more than one blank line between.
pub fn trim_blank_lines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut blank = 0;
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            blank += 1;
            continue;
        }
        if !out.is_empty() {
            out.push_str(if blank > 0 { "\n\n" } else { "\n" });
        }
        blank = 0;
        out.push_str(line);
    }
    out
}

#[cfg(test)]
#[path = "tests/copy.rs"]
mod tests;
