//! Which row a log view draws at each index of its list: the notes above the
//! lines (only at the true start of the output, so the first loaded line is
//! what the viewport anchors to while paging back), the lines, and the
//! error below them.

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

    /// The list index of the window's first line.
    pub fn line_start(&self) -> usize {
        self.lead()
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
