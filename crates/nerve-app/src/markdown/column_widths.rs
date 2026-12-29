//! How wide each column of a table should be. GPUI-free; widths are in rems and
//! cover a column's text only, not its padding.
//!
//! The width a table gets is spent where it saves the most lines. Every column
//! starts narrow; then, again and again, the widening that lowers the table's
//! cost most per rem is made, until the width is used up or every cell is on
//! one line. A wrapped cell costs the square of its lines, so taking one line
//! from a tall cell counts more than from a short one; a cell on one line costs
//! nothing, so short values (a date, a status) get their one line early. A word broken in the
//! middle costs extra, so short words stay whole while a long hash breaks
//! rather than starve the text beside it.

/// A stretch of text that wraps as a whole.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Word {
    pub width: f32,
    /// The spaces after it, which take no room at the end of a line.
    pub space: f32,
    /// A line ends after it in any case.
    pub ends_line: bool,
}

/// The words of a cell.
pub type Cell = Vec<Word>;

/// What a word broken in the middle costs. A cell costs 4 on two lines.
const BROKEN_WORD: f32 = 12.;
/// Where a column with longer words starts.
const START: f32 = 3.;
/// The smallest widening looked at, and the most widths tried for a column.
const STEP: f32 = 0.5;
const MAX_STEPS: f32 = 96.;
const EPSILON: f32 = 1e-3;

/// The lines `cell` takes at `width`, and how many of its words break.
fn wrap(cell: &[Word], width: f32) -> (usize, usize) {
    let width = width.max(0.1) + EPSILON;
    let (mut lines, mut broken, mut x) = (1, 0, 0.);
    for (ix, word) in cell.iter().enumerate() {
        if x > 0. && x + word.width > width {
            lines += 1;
            x = 0.;
        }
        if word.width > width {
            broken += 1;
            let full = (word.width / width).floor();
            lines += full as usize;
            x = word.width - full * width;
        } else {
            x += word.width;
        }
        x += word.space;
        if word.ends_line && ix + 1 < cell.len() {
            lines += 1;
            x = 0.;
        }
    }
    (lines, broken)
}

fn cost(cells: &[Cell], width: f32) -> f32 {
    cells
        .iter()
        .map(|cell| {
            let (lines, broken) = wrap(cell, width);
            let wrapped = if lines > 1 { lines * lines } else { 0 };
            wrapped as f32 + broken as f32 * BROKEN_WORD
        })
        .sum()
}

/// The width of the cell on one line (its longest, with forced line ends).
fn natural(cell: &[Word]) -> f32 {
    let (mut widest, mut x) = (0f32, 0.);
    for word in cell {
        widest = widest.max(x + word.width);
        x = if word.ends_line {
            0.
        } else {
            x + word.width + word.space
        };
    }
    widest
}

/// The widths worth trying for a column, from its start, with their costs.
fn curve(cells: &[Cell], start: f32, room: f32) -> Vec<(f32, f32)> {
    let widest = cells.iter().map(|cell| natural(cell)).fold(0., f32::max);
    let longest = cells.iter().flatten().map(|word| word.width);
    let longest = longest.fold(0., f32::max);
    let end = widest.min(start + room);
    let step = ((end - start) / MAX_STEPS).max(STEP);
    let mut widths: Vec<f32> = (1..)
        .map(|ix| start + ix as f32 * step)
        .take_while(|width| *width < end)
        .chain([start, longest, end])
        .filter(|width| (start..=end.max(start)).contains(width))
        .collect();
    widths.sort_by(f32::total_cmp);
    widths.dedup();
    widths
        .into_iter()
        .map(|width| (width, cost(cells, width)))
        .collect()
}

/// The starting widths: each column's longest word up to [`START`], or less
/// where `available` is too small for that.
fn starts(columns: &[Vec<Cell>], available: f32) -> Vec<f32> {
    let wanted: Vec<f32> = columns
        .iter()
        .map(|cells| {
            let words = cells.iter().flatten().map(|word| word.width);
            words.fold(0., f32::max).min(START)
        })
        .collect();
    let total: f32 = wanted.iter().sum();
    if total <= available {
        return wanted;
    }
    wanted.iter().map(|w| w * available / total).collect()
}

/// The text widths of `columns` (the cells of each), adding up to `available`.
pub fn solve(columns: &[Vec<Cell>], available: f32) -> Vec<f32> {
    let available = available.max(0.);
    let mut widths = starts(columns, available);
    let mut room = available - widths.iter().sum::<f32>();
    let curves: Vec<_> = columns
        .iter()
        .zip(&widths)
        .map(|(cells, start)| curve(cells, *start, room.max(0.)))
        .collect();
    let mut at = vec![0; columns.len()];
    loop {
        // (saved per rem, column, place on its curve)
        let mut best: Option<(f32, usize, usize)> = None;
        for (column, curve) in curves.iter().enumerate() {
            let (width, cost) = curve[at[column]];
            for (ix, (wider, less)) in curve.iter().enumerate().skip(at[column] + 1) {
                if wider - width > room + EPSILON {
                    break;
                }
                let saved = (cost - less) / (wider - width);
                if saved > 0. && best.is_none_or(|(most, ..)| saved > most) {
                    best = Some((saved, column, ix));
                }
            }
        }
        let Some((_, column, ix)) = best else {
            break;
        };
        room -= curves[column][ix].0 - widths[column];
        widths[column] = curves[column][ix].0;
        at[column] = ix;
    }
    // What no cell needs goes to all, in proportion.
    let total: f32 = widths.iter().sum();
    let count = widths.len().max(1) as f32;
    for width in &mut widths {
        *width += room.max(0.)
            * if total > 0. {
                *width / total
            } else {
                1. / count
            };
    }
    widths
}

#[cfg(test)]
#[path = "tests/column_widths.rs"]
mod tests;
