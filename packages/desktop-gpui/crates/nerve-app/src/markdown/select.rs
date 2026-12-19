//! The text a selection copies, from a range of source bytes: blocks the
//! range covers entirely give their Markdown source, blocks it only touches
//! give the selected plain text, as the web's `selection-markdown.ts` keeps
//! lists, emphasis and code only for what was fully selected.

use std::ops::Range;

use super::parse::{Block, BlockKind, Inline};

/// The copy text of the part of `blocks` (of `source`) inside `sel`.
pub fn selected(source: &str, blocks: &[&Block], sel: &Range<usize>) -> String {
    let mut out = Vec::new();
    collect(source, blocks.iter().copied(), sel, &mut out);
    out.join("\n\n")
}

fn collect<'a>(
    source: &str,
    blocks: impl Iterator<Item = &'a Block>,
    sel: &Range<usize>,
    out: &mut Vec<String>,
) {
    for block in blocks {
        match extent(block) {
            Some(extent) => {
                if extent.end <= sel.start || extent.start >= sel.end {
                    continue;
                }
                if sel.start <= extent.start && sel.end >= extent.end {
                    out.push(markdown(source, block));
                } else {
                    partial(source, block, sel, out);
                }
            }
            // A rule has no text: it copies when it lies inside the range.
            None => {
                if sel.start <= block.range.start
                    && sel.end >= block.range.end
                    && matches!(block.kind, BlockKind::Rule)
                {
                    out.push(markdown(source, block));
                }
            }
        }
    }
}

fn markdown(source: &str, block: &Block) -> String {
    source[block.range.clone()].trim_end().to_string()
}

fn partial(source: &str, block: &Block, sel: &Range<usize>, out: &mut Vec<String>) {
    match &block.kind {
        BlockKind::Paragraph(inline) | BlockKind::Heading(_, inline) => {
            out.push(plain(&inline.text, inline_range(inline, sel)));
        }
        BlockKind::Code(code) => {
            out.push(plain(&code.text, code.map.text_range(sel.clone())));
        }
        BlockKind::List { items, .. } => {
            // Items are lines of one list, not separate paragraphs.
            let mut lines = Vec::new();
            for item in items {
                let mut parts = Vec::new();
                collect(source, item.blocks.iter(), sel, &mut parts);
                lines.extend(parts);
            }
            if !lines.is_empty() {
                out.push(lines.join("\n"));
            }
        }
        BlockKind::Quote(children) => collect(source, children.iter(), sel, out),
        BlockKind::Table(table) => {
            let rows = std::iter::once(&table.header).chain(&table.rows);
            let lines: Vec<String> = rows
                .filter_map(|row| {
                    let cells: Vec<String> = row
                        .iter()
                        .filter(|cell| overlaps(cell, sel))
                        .map(|cell| plain(&cell.text, inline_range(cell, sel)))
                        .collect();
                    (!cells.is_empty()).then(|| cells.join("\t"))
                })
                .collect();
            if !lines.is_empty() {
                out.push(lines.join("\n"));
            }
        }
        BlockKind::Rule | BlockKind::Html(_) => {}
    }
}

fn overlaps(inline: &Inline, sel: &Range<usize>) -> bool {
    inline
        .map
        .extent()
        .is_some_and(|e| e.end > sel.start && e.start < sel.end)
}

fn inline_range(inline: &Inline, sel: &Range<usize>) -> Range<usize> {
    inline.map.text_range(sel.clone())
}

/// `text[range]`, moved in to character boundaries.
fn plain(text: &str, range: Range<usize>) -> String {
    let (mut start, mut end) = (range.start.min(text.len()), range.end.min(text.len()));
    while !text.is_char_boundary(start) {
        start += 1;
    }
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.get(start..end.max(start))
        .unwrap_or_default()
        .to_string()
}

/// The source range of a block's text, without the marks around it (`**`, a
/// heading's `#`, fences); `None` for a block without text.
pub fn extent(block: &Block) -> Option<Range<usize>> {
    let union = |a: Option<Range<usize>>, b: Option<Range<usize>>| match (a, b) {
        (Some(a), Some(b)) => Some(a.start.min(b.start)..a.end.max(b.end)),
        (a, b) => a.or(b),
    };
    match &block.kind {
        BlockKind::Paragraph(inline) | BlockKind::Heading(_, inline) => inline.map.extent(),
        BlockKind::Code(code) => code.map.extent(),
        BlockKind::List { items, .. } => items
            .iter()
            .flat_map(|item| &item.blocks)
            .fold(None, |acc, b| union(acc, extent(b))),
        BlockKind::Quote(children) => children.iter().fold(None, |acc, b| union(acc, extent(b))),
        BlockKind::Table(table) => std::iter::once(&table.header)
            .chain(&table.rows)
            .flatten()
            .fold(None, |acc, cell| union(acc, cell.map.extent())),
        BlockKind::Rule | BlockKind::Html(_) => None,
    }
}

#[cfg(test)]
#[path = "tests/select.rs"]
mod tests;
