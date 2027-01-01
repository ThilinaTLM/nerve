//! Atoms: ranges of a [`TextArea`](crate::TextArea)'s text drawn as chips
//! (an icon and a short label, e.g. `@/…/shot.png` as "▣ shot.png"), like
//! the web composer's mention chips. The text itself is unchanged; the caret,
//! selection and deletion treat an atom as one unit.
//!
//! The text area lays out a display string in which every atom's range is
//! replaced by no-break spaces as wide as its chip; [`DisplayMap`] converts
//! offsets both ways.

use std::ops::Range;

use gpui::SharedString;

use crate::IconName;
use crate::label::TextColor;

/// One chip over `range` (byte offsets into the text).
#[derive(Clone, Debug, PartialEq)]
pub struct Atom {
    pub range: Range<usize>,
    pub label: SharedString,
    pub icon: IconName,
    pub icon_color: TextColor,
    /// Shown on hover: the full path or link.
    pub title: Option<SharedString>,
    /// For a chip whose label changes while it shows.
    pub live: Option<LiveLabel>,
}

/// Keeps a chip still while its label changes.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveLabel {
    /// At the chip's right end, such as a running time; may be empty.
    pub detail: SharedString,
    /// The chip is always at least as wide as with this label and detail.
    pub widest: (SharedString, SharedString),
}

/// Finds atoms in a piece of text; ranges are relative to that text.
pub type AtomRecognizer = std::rc::Rc<dyn Fn(&str) -> Vec<Atom>>;

/// A chip's room in the display string: these never wrap, and the label is
/// painted over them in its own size.
pub(crate) const NBSP: char = '\u{a0}';

/// Sorted, non-overlapping, non-empty atoms on character boundaries of `text`.
pub(crate) fn sanitize(text: &str, mut atoms: Vec<Atom>) -> Vec<Atom> {
    atoms.retain(|a| {
        a.range.start < a.range.end
            && a.range.end <= text.len()
            && text.is_char_boundary(a.range.start)
            && text.is_char_boundary(a.range.end)
    });
    atoms.sort_by_key(|a| a.range.start);
    let mut out: Vec<Atom> = Vec::with_capacity(atoms.len());
    for atom in atoms {
        if out
            .last()
            .is_none_or(|last| last.range.end <= atom.range.start)
        {
            out.push(atom);
        }
    }
    out
}

/// Moves atoms over an edit that replaced `range` with `inserted` bytes:
/// atoms before it stay, atoms after it shift, and atoms it touches inside
/// are dropped (a partly edited chip becomes plain text).
pub(crate) fn map_through_edit(atoms: &mut Vec<Atom>, range: &Range<usize>, inserted: usize) {
    atoms.retain_mut(|atom| {
        if atom.range.end <= range.start {
            true
        } else if atom.range.start >= range.end {
            let shift = |o: usize| o - range.len() + inserted;
            atom.range = shift(atom.range.start)..shift(atom.range.end);
            true
        } else {
            false
        }
    });
}

/// Adds `found` (relative to `base`), replacing atoms they overlap.
pub(crate) fn add(atoms: &mut Vec<Atom>, found: Vec<Atom>, base: usize) {
    for mut atom in found {
        atom.range = atom.range.start + base..atom.range.end + base;
        atoms.retain(|a| a.range.end <= atom.range.start || a.range.start >= atom.range.end);
        atoms.push(atom);
    }
    atoms.sort_by_key(|a| a.range.start);
}

/// The whitespace-delimited span around `range`: recognition after a paste
/// or insert looks at whole tokens, as the web composer does.
pub(crate) fn token_span(text: &str, range: Range<usize>) -> Range<usize> {
    let start = text[..range.start]
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map(|(i, c)| i + c.len_utf8())
        .unwrap_or(0);
    let end = text[range.end..]
        .char_indices()
        .find(|(_, c)| c.is_whitespace())
        .map(|(i, _)| range.end + i)
        .unwrap_or(text.len());
    start..end
}

/// Where the caret goes stepping left from `offset` (`previous` is the
/// grapheme before it): the start of an atom it ends in or is inside.
pub(crate) fn previous_stop(atoms: &[Atom], offset: usize, previous: usize) -> usize {
    atoms
        .iter()
        .find(|a| a.range.start < offset && offset <= a.range.end)
        .map_or(previous, |a| a.range.start)
}

/// Stepping right: the end of an atom `offset` starts or is inside.
pub(crate) fn next_stop(atoms: &[Atom], offset: usize, next: usize) -> usize {
    atoms
        .iter()
        .find(|a| a.range.start <= offset && offset < a.range.end)
        .map_or(next, |a| a.range.end)
}

/// `label` with at most `keep` characters, without its middle: both ends say
/// more than the start alone, such as a file's extension.
pub(crate) fn shorten(label: &str, keep: usize) -> SharedString {
    let chars: Vec<char> = label.chars().collect();
    if chars.len() <= keep {
        return label.to_string().into();
    }
    let tail = keep / 2;
    let head = keep - tail;
    let mut short: String = chars[..head].iter().collect();
    short.push('…');
    short.extend(&chars[chars.len() - tail..]);
    short.into()
}

/// `range` widened so it cuts no atom.
pub(crate) fn snap_out(atoms: &[Atom], mut range: Range<usize>) -> Range<usize> {
    for atom in atoms {
        if atom.range.start < range.start && range.start < atom.range.end {
            range.start = atom.range.start;
        }
        if atom.range.start < range.end && range.end < atom.range.end {
            range.end = atom.range.end;
        }
    }
    range.end = range.end.max(range.start);
    range
}

/// An atom's place in the display string.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Mapped {
    pub buffer: Range<usize>,
    pub display: Range<usize>,
    /// Index into the atoms.
    pub ix: usize,
}

/// What a masked field shows for each character.
const MASK: char = '•';

/// Offsets between the text and the display string.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DisplayMap {
    pub atoms: Vec<Mapped>,
    /// A masked (password) field: the text offset of each character, and
    /// the text's end.
    mask: Option<Vec<usize>>,
}

impl DisplayMap {
    /// The display string for `text` with `atoms` (sanitized) and its map.
    /// `spaces` has the number of no-break spaces each chip takes.
    pub fn build(text: &str, atoms: &[Atom], spaces: &[usize]) -> (String, Self) {
        let mut display = String::with_capacity(text.len());
        let mut mapped = Vec::with_capacity(atoms.len());
        let mut pos = 0;
        for (ix, (atom, spaces)) in atoms.iter().zip(spaces).enumerate() {
            display.push_str(&text[pos..atom.range.start]);
            let start = display.len();
            display.extend(std::iter::repeat_n(NBSP, *spaces));
            mapped.push(Mapped {
                buffer: atom.range.clone(),
                display: start..display.len(),
                ix,
            });
            pos = atom.range.end;
        }
        display.push_str(&text[pos..]);
        (
            display,
            Self {
                atoms: mapped,
                mask: None,
            },
        )
    }

    /// One bullet for every character of `text`.
    pub fn masked(text: &str) -> (String, Self) {
        let mut starts: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
        let display = MASK.to_string().repeat(starts.len());
        starts.push(text.len());
        let map = Self {
            mask: Some(starts),
            ..Self::default()
        };
        (display, map)
    }

    /// The display offset of a text offset; an offset inside an atom maps
    /// to the chip's start.
    pub fn to_display(&self, offset: usize) -> usize {
        if let Some(starts) = &self.mask {
            return starts.partition_point(|at| *at < offset) * MASK.len_utf8();
        }
        let mut delta: isize = 0;
        for atom in &self.atoms {
            if atom.buffer.end <= offset {
                delta += atom.display.len() as isize - atom.buffer.len() as isize;
            } else if atom.buffer.start < offset {
                return atom.display.start;
            } else {
                break;
            }
        }
        (offset as isize + delta) as usize
    }

    /// The text offset of a display offset; inside a chip, its nearer edge.
    pub fn to_buffer(&self, offset: usize) -> usize {
        if let Some(starts) = &self.mask {
            let ix = (offset / MASK.len_utf8()).min(starts.len().saturating_sub(1));
            return starts.get(ix).copied().unwrap_or(0);
        }
        let mut delta: isize = 0;
        for atom in &self.atoms {
            if offset <= atom.display.start {
                break;
            }
            if offset < atom.display.end {
                let into = offset - atom.display.start;
                return if into * 2 < atom.display.len() {
                    atom.buffer.start
                } else {
                    atom.buffer.end
                };
            }
            delta += atom.buffer.len() as isize - atom.display.len() as isize;
        }
        (offset as isize + delta) as usize
    }

    /// `range` in display offsets, minus the parts inside atoms (for
    /// highlights, which never style a chip).
    pub fn ranges_outside_atoms(&self, range: &Range<usize>) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        let mut start = range.start;
        for atom in &self.atoms {
            if atom.buffer.end <= start {
                continue;
            }
            if atom.buffer.start >= range.end {
                break;
            }
            if start < atom.buffer.start {
                out.push(start..atom.buffer.start);
            }
            start = atom.buffer.end;
        }
        if start < range.end {
            out.push(start..range.end);
        }
        out.into_iter()
            .map(|r| self.to_display(r.start)..self.to_display(r.end))
            .collect()
    }
}

#[cfg(test)]
#[path = "tests/text_atoms.rs"]
mod tests;
