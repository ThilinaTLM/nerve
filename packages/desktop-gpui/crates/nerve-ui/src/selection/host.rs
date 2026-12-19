//! What the last frame painted: every [`Selectable`](super::Selectable) text
//! registers its layout here, so a pointer position resolves to a [`Pos`] and
//! the selection paints behind the right text.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{App, Bounds, Global, Pixels, Point, SharedString, TextLayout};

use super::map::SourceMap;
use super::model::{Pos, TextKind, Unit, unit_range};

/// A text as painted in the last frame.
#[derive(Clone)]
pub struct Piece {
    pub row: usize,
    pub slot: u32,
    pub kind: TextKind,
    pub layout: TextLayout,
    /// The visible part of the layout (clipped by scroll containers).
    pub bounds: Bounds<Pixels>,
    /// The rendered text.
    pub text: SharedString,
    pub map: SourceMap,
}

/// A pointer position resolved to a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub pos: Pos,
    /// Index of the piece in the host's list.
    pub piece: usize,
    /// Byte index into the piece's rendered text.
    pub index: usize,
}

#[derive(Default)]
pub struct Host {
    pieces: RefCell<Vec<Piece>>,
    range: RefCell<Option<Range<Pos>>>,
}

impl Host {
    pub fn new() -> Rc<Self> {
        Rc::default()
    }

    /// Forgets the pieces; call before painting the rows.
    pub fn begin_frame(&self) {
        self.pieces.borrow_mut().clear();
    }

    pub fn register(&self, piece: Piece) {
        self.pieces.borrow_mut().push(piece);
    }

    pub fn piece_count(&self) -> usize {
        self.pieces.borrow().len()
    }

    /// Sets the range to paint; returns whether it changed.
    pub fn set_range(&self, range: Option<Range<Pos>>) -> bool {
        self.range.replace(range.clone()) != range
    }

    pub fn range(&self) -> Option<Range<Pos>> {
        self.range.borrow().clone()
    }

    /// The text nearest to `point`: the one containing it, else the closest
    /// vertically, then horizontally. `None` when nothing is painted.
    pub fn hit(&self, point: Point<Pixels>) -> Option<Hit> {
        let pieces = self.pieces.borrow();
        let (ix, piece) = pieces
            .iter()
            .enumerate()
            .filter(|(_, piece)| !piece.text.is_empty())
            .min_by(|(_, a), (_, b)| {
                distance(&a.bounds, point)
                    .partial_cmp(&distance(&b.bounds, point))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })?;
        let index = match piece.layout.index_for_position(point) {
            Ok(ix) | Err(ix) => ix,
        }
        .min(piece.text.len());
        let index = floor_boundary(&piece.text, index);
        Some(Hit {
            pos: Pos::new(piece.row, piece.slot, piece.map.to_source(index)),
            piece: ix,
            index,
        })
    }

    /// Whether `point` is within `slop` of painted text (vertically) or on it:
    /// where a press may start a selection.
    pub fn near_text(&self, point: Point<Pixels>, slop: Pixels) -> bool {
        self.pieces.borrow().iter().any(|piece| {
            let b = &piece.bounds;
            point.y >= b.top() - slop && point.y <= b.bottom() + slop
        })
    }

    /// The `unit` around the text `hit` is in, as positions.
    pub fn unit(&self, hit: &Hit, unit: Unit) -> Range<Pos> {
        if unit == Unit::Char {
            return hit.pos..hit.pos;
        }
        let pieces = self.pieces.borrow();
        let piece = &pieces[hit.piece];
        let range = unit_range(&piece.text, hit.index, unit, piece.kind);
        let at = |index: usize| Pos::new(piece.row, piece.slot, piece.map.to_source(index));
        at(range.start)..at(range.end)
    }
}

/// Distance from `point` to the bounds, as (vertical, horizontal).
fn distance(bounds: &Bounds<Pixels>, point: Point<Pixels>) -> (f32, f32) {
    let outside = |value: Pixels, min: Pixels, max: Pixels| {
        if value < min {
            f32::from(min - value)
        } else if value > max {
            f32::from(value - max)
        } else {
            0.
        }
    };
    (
        outside(point.y, bounds.top(), bounds.bottom()),
        outside(point.x, bounds.left(), bounds.right()),
    )
}

fn floor_boundary(text: &str, mut index: usize) -> usize {
    while !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

/// The host and rank of the row being built: set around each row's render, so
/// text deep inside it can join the selection without threading the scope
/// through every renderer. Elements read it when they are built, never later.
#[derive(Clone)]
pub struct RowScope {
    pub host: Rc<Host>,
    pub row: usize,
}

#[derive(Default)]
struct Current(Option<RowScope>);

impl Global for Current {}

pub fn set_current_row(cx: &mut App, scope: Option<RowScope>) {
    cx.set_global(Current(scope));
}

pub fn current_row(cx: &App) -> Option<RowScope> {
    cx.try_global::<Current>().and_then(|c| c.0.clone())
}

/// One text of a row that can be selected.
#[derive(Clone)]
pub struct TextSlot {
    pub scope: RowScope,
    pub slot: u32,
}

impl TextSlot {
    /// The slot `slot` of the row being built, if the row is selectable.
    pub fn current(cx: &App, slot: u32) -> Option<Self> {
        Some(Self {
            scope: current_row(cx)?,
            slot,
        })
    }
}

#[cfg(test)]
#[path = "tests/host.rs"]
mod tests;
