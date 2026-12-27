//! The selection model: positions in rows of text, kept as (row, text
//! slot, source offset) so a selection survives the row being recycled,
//! scrolled out of view or appended to.

use std::ops::Range;

use crate::text_units::{line_end, line_start, word_range_at};

/// A position among the rows, by the row's rank (its index in the list).
/// Ordered by row, then text slot, then source offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pos {
    pub row: usize,
    /// Which text of the row (a message's body, a reasoning step).
    pub slot: u32,
    /// Byte offset into that text's source.
    pub at: usize,
}

impl Pos {
    pub fn new(row: usize, slot: u32, at: usize) -> Self {
        Self { row, slot, at }
    }
}

/// A [`Pos`] that names its row by key, which stays valid when ranks shift.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Anchor<K> {
    pub row: K,
    pub slot: u32,
    pub at: usize,
}

impl<K: Clone> Anchor<K> {
    pub fn new(row: K, pos: Pos) -> Self {
        Self {
            row,
            slot: pos.slot,
            at: pos.at,
        }
    }

    /// The position now, `None` when the row is gone.
    pub fn pos(&self, rank: &impl Fn(&K) -> Option<usize>) -> Option<Pos> {
        Some(Pos::new(rank(&self.row)?, self.slot, self.at))
    }
}

/// What a drag extends by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unit {
    #[default]
    Char,
    Word,
    /// A line of code or a whole paragraph.
    Block,
}

/// How a text selects as a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextKind {
    /// Prose: a block is the whole text.
    Prose,
    /// Code: a block is a line.
    Code,
}

/// The range of `unit` around byte `index` of `text`.
pub fn unit_range(text: &str, index: usize, unit: Unit, kind: TextKind) -> Range<usize> {
    let index = index.min(text.len());
    match unit {
        Unit::Char => index..index,
        Unit::Word => word_range_at(text, index),
        Unit::Block => match kind {
            TextKind::Prose => 0..text.len(),
            TextKind::Code => line_start(text, index)..line_end(text, index),
        },
    }
}

/// Anchor and head of a selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection<K> {
    pub anchor: Anchor<K>,
    pub head: Anchor<K>,
}

impl<K: Clone + PartialEq> Selection<K> {
    /// The selected range, in order; `None` when it is empty or a row is gone.
    pub fn range(&self, rank: &impl Fn(&K) -> Option<usize>) -> Option<Range<Pos>> {
        let (a, b) = (self.anchor.pos(rank)?, self.head.pos(rank)?);
        (a != b).then(|| a.min(b)..a.max(b))
    }
}

/// The part of `range` inside the text `slot` of `row`, as source offsets
/// (`usize::MAX` for "to the end"); `None` when the range does not touch it.
pub fn local_range(range: &Range<Pos>, row: usize, slot: u32) -> Option<Range<usize>> {
    let key = (row, slot);
    let start = (range.start.row, range.start.slot);
    let end = (range.end.row, range.end.slot);
    if key < start || key > end {
        return None;
    }
    let from = if key == start { range.start.at } else { 0 };
    let to = if key == end { range.end.at } else { usize::MAX };
    (from < to || to == usize::MAX).then_some(from..to)
}

/// Anchor and head after dragging to `unit` from a selection that started as
/// `origin` (a word or block): the selection always covers the origin.
pub fn extend_unit(origin: &Range<Pos>, unit: &Range<Pos>) -> (Pos, Pos) {
    if unit.start < origin.start {
        (origin.end, unit.start)
    } else {
        (origin.start, unit.end.max(origin.end))
    }
}

#[cfg(test)]
#[path = "tests/model.rs"]
mod tests;
