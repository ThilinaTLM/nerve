//! What copying a selection across rows produces: each text the range
//! touches gives its part (Markdown for what is fully selected, plain text
//! for the rest), and the parts are joined by blank lines, as the web's
//! `selectionToMarkdown` joins them.

use std::ops::Range;

use nerve_ui::selection::{Pos, local_range};

use crate::markdown::MarkdownDoc;

/// A selectable text of a row, as its source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub row: usize,
    pub slot: u32,
    pub text: String,
    /// The text is Markdown (assistant text, reasoning); otherwise it is
    /// plain (a user's message).
    pub markdown: bool,
}

/// The copy text of `range` over `sources` (in row and slot order).
pub fn assemble(sources: &[Source], range: &Range<Pos>) -> String {
    let parts: Vec<String> = sources
        .iter()
        .filter_map(|source| {
            let local = local_range(range, source.row, source.slot)?;
            let text = &source.text;
            let end = floor_boundary(text, local.end.min(text.len()));
            let start = floor_boundary(text, local.start.min(end));
            let part = if source.markdown {
                MarkdownDoc::new(text, false).selected_text(start..end)
            } else {
                text[start..end].to_string()
            };
            (!part.trim().is_empty()).then_some(part)
        })
        .collect();
    trim_blank_lines(&parts.join("\n\n"))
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
