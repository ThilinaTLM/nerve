//! Which row a log view draws at each index of its list: the notes above the
//! lines (only at the true start of the output, so the first loaded line is
//! what the viewport anchors to while paging back), the lines, and the
//! error below them. [`RowKey`] tells the list which rows it already knows.

use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// "Earlier output is no longer retained."
    Retention,
    /// `$ command`.
    Command,
    /// "No output yet." or "Loading output…".
    Empty,
    /// The line at this index of the window.
    Line(usize),
    /// Loading failed; offers a retry.
    Error,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RowMap {
    pub retention: bool,
    pub command: bool,
    pub empty: bool,
    pub lines: usize,
    pub error: bool,
}

impl RowMap {
    /// Rows before the first line.
    fn lead(&self) -> usize {
        usize::from(self.retention) + usize::from(self.command) + usize::from(self.empty)
    }

    pub fn count(&self) -> usize {
        self.lead() + self.lines + usize::from(self.error)
    }

    pub fn at(&self, ix: usize) -> Row {
        let mut notes = [
            (self.retention, Row::Retention),
            (self.command, Row::Command),
            (self.empty, Row::Empty),
        ]
        .into_iter()
        .filter(|(shown, _)| *shown)
        .map(|(_, row)| row);
        if let Some(row) = notes.nth(ix) {
            return row;
        }
        let ix = ix - self.lead();
        if ix < self.lines {
            Row::Line(ix)
        } else {
            Row::Error
        }
    }
}

/// What a row is, whatever its index: the list keeps the heights and the
/// place of rows whose key stays, and the selection is anchored to keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowKey {
    Retention,
    Command,
    Empty,
    Line(String),
    Error,
}

/// The replacements that turn `old` into `new`, the last rows first, so each
/// range is valid when it is applied: `(old rows, how many replace them)`.
/// Lines are only added and removed at the ends, so the rows both share are
/// one run.
pub fn changes(old: &[RowKey], new: &[RowKey]) -> Vec<(Range<usize>, usize)> {
    let (from, to) = shared_start(old, new).unwrap_or((old.len(), new.len()));
    let run = old[from..]
        .iter()
        .zip(&new[to..])
        .take_while(|(a, b)| a == b)
        .count();
    let tail = (from + run..old.len(), new.len() - to - run);
    let head = (0..from, to);
    let mut out = Vec::new();
    if !tail.0.is_empty() || tail.1 > 0 {
        out.push(tail);
    }
    if old[..from] != new[..to] {
        out.push(head);
    }
    out
}

/// Where the first line both have is in each: one of them starts with it.
fn shared_start(old: &[RowKey], new: &[RowKey]) -> Option<(usize, usize)> {
    let first = |rows: &[RowKey]| rows.iter().position(|row| matches!(row, RowKey::Line(_)));
    let (old_first, new_first) = (first(old)?, first(new)?);
    if let Some(at) = old.iter().position(|row| *row == new[new_first]) {
        return Some((at, new_first));
    }
    let at = new.iter().position(|row| *row == old[old_first])?;
    Some((old_first, at))
}
