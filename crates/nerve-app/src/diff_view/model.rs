//! The diff behind `DiffView`: the two texts of a file diffed by line into
//! one unified line list, folded and paired into display rows. GPUI-free.
//!
//! The web shows `@codemirror/merge` with `collapseUnchanged: { margin: 3,
//! minSize: 6 }` over the daemon's `original` / `modified` texts; this is the
//! same shape: unchanged stretches fold to a "N unchanged lines" row that
//! expands on click.

use std::collections::HashSet;
use std::ops::Range;
use std::time::Duration;

use nerve_ui::components::{SyntaxRole, SyntaxSpans};
use similar::{Algorithm, ChangeTag, TextDiff};

/// Unchanged lines kept around a change when folding.
pub const FOLD_MARGIN: usize = 3;
/// Fewest hidden lines worth a fold row.
pub const FOLD_MIN: usize = 6;
/// Lines per side beyond which no diff is computed.
pub const MAX_LINES: usize = 40_000;
/// The diff gives up on precision after this long.
const DIFF_BUDGET: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Unified,
    Split,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Context,
    Added,
    Removed,
}

/// Which text a line's bytes are in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Original,
    Modified,
}

/// One line of the unified diff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub kind: LineKind,
    /// 1-based line numbers; context lines have both.
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub side: Side,
    /// The line's bytes in its side's text, without the line ending.
    pub range: Range<usize>,
}

/// What the view shows for a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiffContent {
    Text {
        original: String,
        modified: String,
    },
    Binary,
    /// The source could not provide the contents (the reason, as shown).
    #[allow(dead_code, reason = "for PR file diffs the daemon reports unavailable")]
    Unavailable(String),
}

/// A display row. Indices are into [`DiffModel::lines`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Line(usize),
    /// Split layout: the old and new line side by side.
    Pair(Option<usize>, Option<usize>),
    /// Lines `from..to` are folded; `from` identifies the fold.
    Fold {
        from: usize,
        to: usize,
    },
}

impl Row {
    /// The first of the row's lines; it grows from row to row.
    pub fn first_line(&self) -> usize {
        match *self {
            Row::Line(ix) | Row::Fold { from: ix, .. } => ix,
            Row::Pair(left, right) => left.or(right).unwrap_or(0),
        }
    }
}

/// The row that shows `line`, or the fold it is in.
pub fn row_at(rows: &[Row], line: usize) -> usize {
    rows.partition_point(|row| row.first_line() <= line)
        .saturating_sub(1)
}

#[derive(Debug)]
pub struct DiffModel {
    pub original: String,
    pub modified: String,
    pub lines: Vec<Line>,
    /// Changed byte ranges inside paired changed lines, by line index.
    pub words: std::collections::HashMap<usize, Vec<Range<usize>>>,
    pub additions: usize,
    pub deletions: usize,
}

impl DiffModel {
    /// `None` when a side is over [`MAX_LINES`].
    pub fn new(original: String, modified: String) -> Option<DiffModel> {
        if original.lines().count() > MAX_LINES || modified.lines().count() > MAX_LINES {
            return None;
        }
        let old_starts = line_starts(&original);
        let new_starts = line_starts(&modified);
        let diff = TextDiff::configure()
            .algorithm(Algorithm::Myers)
            .timeout(DIFF_BUDGET)
            .diff_lines(&original, &modified);
        let mut lines = Vec::new();
        let (mut additions, mut deletions) = (0, 0);
        for change in diff.iter_all_changes() {
            let old_ix = change.old_index();
            let new_ix = change.new_index();
            let (kind, side, ix, starts, text) = match change.tag() {
                ChangeTag::Delete => {
                    deletions += 1;
                    (
                        LineKind::Removed,
                        Side::Original,
                        old_ix,
                        &old_starts,
                        &original,
                    )
                }
                ChangeTag::Insert => {
                    additions += 1;
                    (
                        LineKind::Added,
                        Side::Modified,
                        new_ix,
                        &new_starts,
                        &modified,
                    )
                }
                ChangeTag::Equal => (
                    LineKind::Context,
                    Side::Modified,
                    new_ix,
                    &new_starts,
                    &modified,
                ),
            };
            let Some(ix) = ix else { continue };
            let start = starts[ix];
            let end = starts.get(ix + 1).copied().unwrap_or(text.len());
            lines.push(Line {
                kind,
                old: old_ix.map(|i| i as u32 + 1),
                new: new_ix.map(|i| i as u32 + 1),
                side,
                range: start..start + trim_eol(&text[start..end]).len(),
            });
        }
        let words = super::words::pair_words(&lines, &original, &modified);
        Some(DiffModel {
            original,
            modified,
            lines,
            words,
            additions,
            deletions,
        })
    }

    pub fn has_changes(&self) -> bool {
        self.additions + self.deletions > 0
    }

    pub fn text(&self, line: &Line) -> &str {
        let source = match line.side {
            Side::Original => &self.original,
            Side::Modified => &self.modified,
        };
        &source[line.range.clone()]
    }

    /// Runs of unchanged lines worth folding: `(from, to)` over `lines`,
    /// after keeping [`FOLD_MARGIN`] lines beside changes (none at the very
    /// start or end of the file).
    pub fn folds(&self) -> Vec<(usize, usize)> {
        let mut folds = Vec::new();
        let n = self.lines.len();
        let mut i = 0;
        while i < n {
            if self.lines[i].kind != LineKind::Context {
                i += 1;
                continue;
            }
            let start = i;
            while i < n && self.lines[i].kind == LineKind::Context {
                i += 1;
            }
            let from = if start == 0 {
                start
            } else {
                start + FOLD_MARGIN
            };
            let to = if i == n {
                i
            } else {
                i.saturating_sub(FOLD_MARGIN)
            };
            if to > from && to - from >= FOLD_MIN {
                folds.push((from, to));
            }
        }
        folds
    }

    /// The rows to show: folds not in `expanded` (by their `from`) collapse.
    pub fn rows(&self, layout: Layout, expanded: &HashSet<usize>) -> Vec<Row> {
        let folds = self.folds();
        let mut rows = Vec::new();
        let mut i = 0;
        let mut next_fold = folds.iter().peekable();
        while i < self.lines.len() {
            if let Some(&&(from, to)) = next_fold.peek()
                && from == i
            {
                next_fold.next();
                if !expanded.contains(&from) {
                    rows.push(Row::Fold { from, to });
                    i = to;
                    continue;
                }
            }
            match (layout, self.lines[i].kind) {
                (Layout::Unified, _) => {
                    rows.push(Row::Line(i));
                    i += 1;
                }
                (Layout::Split, LineKind::Context) => {
                    rows.push(Row::Pair(Some(i), Some(i)));
                    i += 1;
                }
                (Layout::Split, _) => {
                    // A change block: removals then additions, paired up.
                    let start = i;
                    while i < self.lines.len() && self.lines[i].kind != LineKind::Context {
                        i += 1;
                    }
                    let of = |kind| -> Vec<usize> {
                        (start..i).filter(|&j| self.lines[j].kind == kind).collect()
                    };
                    let removed = of(LineKind::Removed);
                    let added = of(LineKind::Added);
                    for k in 0..removed.len().max(added.len()) {
                        rows.push(Row::Pair(removed.get(k).copied(), added.get(k).copied()));
                    }
                }
            }
        }
        rows
    }

    /// Whether the row shows a change.
    pub fn row_changed(&self, row: &Row) -> bool {
        let changed = |ix: &usize| self.lines[*ix].kind != LineKind::Context;
        match row {
            Row::Line(ix) => changed(ix),
            Row::Pair(l, r) => l.iter().chain(r).any(changed),
            Row::Fold { .. } => false,
        }
    }

    /// The first row of each run of changed rows.
    pub fn change_rows(&self, rows: &[Row]) -> Vec<usize> {
        let mut starts = Vec::new();
        let mut previous = false;
        for (ix, row) in rows.iter().enumerate() {
            let changed = self.row_changed(row);
            if changed && !previous {
                starts.push(ix);
            }
            previous = changed;
        }
        starts
    }

    /// Digits needed for the largest line number.
    pub fn number_width(&self) -> usize {
        let max = self
            .lines
            .iter()
            .flat_map(|l| l.old.into_iter().chain(l.new))
            .max()
            .unwrap_or(1);
        max.to_string().len().max(2)
    }
}

fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        starts.push(at);
        at += line.len();
    }
    starts
}

fn trim_eol(line: &str) -> &str {
    let line = line.strip_suffix('\n').unwrap_or(line);
    line.strip_suffix('\r').unwrap_or(line)
}

/// The part of `spans` (over a whole text) inside `line`, relative to it.
pub fn line_spans(spans: &SyntaxSpans, line: &Range<usize>) -> Vec<(Range<usize>, SyntaxRole)> {
    let first = spans.partition_point(|(range, _)| range.end <= line.start);
    spans[first..]
        .iter()
        .take_while(|(range, _)| range.start < line.end)
        .map(|(range, role)| {
            (
                range.start.max(line.start) - line.start..range.end.min(line.end) - line.start,
                *role,
            )
        })
        .collect()
}

#[cfg(test)]
#[path = "tests/model.rs"]
mod tests;
