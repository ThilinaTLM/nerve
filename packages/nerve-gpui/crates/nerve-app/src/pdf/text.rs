//! The text layer of a PDF page: the glyphs an engine reports, laid out into
//! lines in reading order, with a box per character for hit
//! testing and highlights. Pure geometry, so it is tested without a PDF.
//!
//! Layout works in a frame per writing direction: `a` runs along a line
//! (left to right for horizontal text, top to bottom for vertical text) and
//! `b` runs across lines in reading progression (down for horizontal text,
//! leftwards for vertical text).
//!
//! 1. Glyphs in drawing order form fragments (same direction and baseline,
//!    small gaps); duplicate glyphs (fake bold, fill-then-stroke) are dropped
//!    and glyphs without Unicode stay as placeholders that hold a line
//!    together without adding text.
//! 2. Fragments on one baseline merge into lines; a gap wider than a space
//!    becomes a synthetic space.
//! 3. Lines of the dominant direction are ordered by Breuel's rules (above
//!    and overlapping, or before along the line with nothing in between that
//!    spans both), so the columns of a two-column page don't interleave;
//!    lines in other directions (margin stamps) follow.

use std::collections::HashSet;
use std::ops::Range;

/// An axis-aligned rectangle in page points (top-left origin, y down).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    fn bounding(points: &[(f32, f32)]) -> Self {
        let mut rect = Rect {
            x0: f32::INFINITY,
            y0: f32::INFINITY,
            x1: f32::NEG_INFINITY,
            y1: f32::NEG_INFINITY,
        };
        for &(x, y) in points {
            rect.x0 = rect.x0.min(x);
            rect.y0 = rect.y0.min(y);
            rect.x1 = rect.x1.max(x);
            rect.y1 = rect.y1.max(y);
        }
        rect
    }

    pub fn union(self, other: Rect) -> Rect {
        Rect {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }
}

/// One glyph as drawn, in page points (top-left origin, y down).
#[derive(Clone, Debug, PartialEq)]
pub struct RawGlyph {
    /// The glyph's Unicode text (one character, or several for a ligature);
    /// empty when the font doesn't map it, so it only holds its line
    /// together.
    pub text: String,
    /// The glyph's em box: origin, end of the advance, then the two top
    /// corners (for vertical writing, the box as drawn).
    pub quad: [(f32, f32); 4],
    /// Unit vector of the line direction (the advance direction).
    pub dir: (f32, f32),
    /// Font size in page points.
    pub size: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CharKind {
    /// Ink from the PDF.
    Glyph,
    /// A space for a gap between glyphs; its box is the gap.
    Space,
    /// A line break; its box is a zero-width edge at the end of the line.
    Break,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextChar {
    /// Byte offset of the character in [`PageText::text`].
    pub byte: u32,
    pub rect: Rect,
    pub kind: CharKind,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextLine {
    /// Indices into [`PageText::chars`], without the line break after it.
    pub chars: Range<usize>,
    pub rect: Rect,
    /// Unit vector along the line.
    pub dir: (f32, f32),
}

/// A page's text in reading order. `chars` has one entry per character of
/// `text`; selections and matches address characters by index into it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageText {
    pub text: String,
    pub chars: Vec<TextChar>,
    pub lines: Vec<TextLine>,
}

impl PageText {
    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    /// Byte offset of character `index` (`text.len()` at the end).
    pub fn byte_of(&self, index: usize) -> usize {
        self.chars
            .get(index)
            .map_or(self.text.len(), |c| c.byte as usize)
    }

    /// The character at byte offset `byte`, or the one after it when `byte`
    /// falls inside a character.
    pub fn index_of_byte(&self, byte: usize) -> usize {
        self.chars.partition_point(|c| (c.byte as usize) < byte)
    }

    /// The text of characters `range`.
    pub fn slice(&self, range: Range<usize>) -> &str {
        &self.text[self.byte_of(range.start)..self.byte_of(range.end)]
    }

    /// Approximate heap size, for the text cache budget.
    pub fn bytes(&self) -> usize {
        self.text.len()
            + self.chars.len() * std::mem::size_of::<TextChar>()
            + self.lines.len() * std::mem::size_of::<TextLine>()
    }
}

/// An interval along one axis of a frame.
type Span = (f32, f32);
/// A box in a frame: its span along the lines, then across them.
pub(crate) type FrameBox = (Span, Span);

/// A gap wider than this many ems becomes a space.
const SPACE_GAP: f32 = 0.15;
/// A gap wider than this many ems splits a line.
const LINE_GAP: f32 = 1.5;
/// Glyphs that overlap by more than this many ems start a new fragment.
const BACKTRACK: f32 = 0.5;
/// Lines whose boxes overlap by this share of the smaller height share a baseline.
const BASELINE_OVERLAP: f32 = 0.5;
/// Beyond this many lines, ordering falls back to a positional sort.
const MAX_ORDERED_LINES: usize = 600;

/// Lays `glyphs` (in drawing order) out into a page's text.
pub fn layout(glyphs: &[RawGlyph]) -> PageText {
    let glyphs = prepare(glyphs);
    if glyphs.is_empty() {
        return PageText::default();
    }
    let fragments = fragments(&glyphs);
    let lines = lines(fragments);
    let order = order(&glyphs, &lines);
    emit(&glyphs, &lines, &order)
}

/// A glyph with its geometry in its direction's frame.
struct Glyph {
    text: String,
    quad: [(f32, f32); 4],
    dir: (f32, f32),
    /// Direction bucket (whole degrees), for grouping.
    angle: i32,
    size: f32,
    a: (f32, f32),
    b: (f32, f32),
    /// The PDF drew a space after this glyph.
    space_after: bool,
}

fn frame(dir: (f32, f32), (x, y): (f32, f32)) -> (f32, f32) {
    (x * dir.0 + y * dir.1, x * -dir.1 + y * dir.0)
}

/// The page rectangle covering `a` × `b` in `dir`'s frame.
fn unframe(dir: (f32, f32), a: (f32, f32), b: (f32, f32)) -> Rect {
    let point = |a: f32, b: f32| (a * dir.0 - b * dir.1, a * dir.1 + b * dir.0);
    Rect::bounding(&[
        point(a.0, b.0),
        point(a.1, b.0),
        point(a.0, b.1),
        point(a.1, b.1),
    ])
}

fn span(dir: (f32, f32), quad: &[(f32, f32); 4]) -> ((f32, f32), (f32, f32)) {
    let (mut a, mut b) = (
        (f32::INFINITY, f32::NEG_INFINITY),
        (f32::INFINITY, f32::NEG_INFINITY),
    );
    for p in quad {
        let (pa, pb) = frame(dir, *p);
        a = (a.0.min(pa), a.1.max(pa));
        b = (b.0.min(pb), b.1.max(pb));
    }
    (a, b)
}

fn angle_of(dir: (f32, f32)) -> i32 {
    (dir.1.atan2(dir.0).to_degrees().round() as i32).rem_euclid(360)
}

fn same_angle(a: i32, b: i32) -> bool {
    let d = (a - b).rem_euclid(360);
    d <= 2 || d >= 358
}

/// Normalizes glyph text, drops whitespace glyphs (remembering them as
/// spaces after the previous glyph), unmapped glyphs and duplicates.
fn prepare(raw: &[RawGlyph]) -> Vec<Glyph> {
    let mut out: Vec<Glyph> = Vec::with_capacity(raw.len());
    let mut seen = HashSet::new();
    for g in raw {
        if !(g.size.is_finite()
            && g.size > 0.0
            && g.quad.iter().all(|p| p.0.is_finite() && p.1.is_finite()))
        {
            continue;
        }
        let text = normalize(&g.text);
        if !text.is_empty() && text.chars().all(char::is_whitespace) {
            if let Some(last) = out.last_mut() {
                last.space_after = true;
            }
            continue;
        }
        let key = (
            text.clone(),
            (g.quad[0].0 * 4.0).round() as i64,
            (g.quad[0].1 * 4.0).round() as i64,
        );
        if !seen.insert(key) {
            continue;
        }
        let (a, b) = span(g.dir, &g.quad);
        out.push(Glyph {
            text,
            quad: g.quad,
            dir: g.dir,
            angle: angle_of(g.dir),
            size: g.size,
            a,
            b,
            space_after: false,
        });
    }
    out
}

/// Expands Latin ligatures, turns odd spaces into plain ones and drops
/// control characters and soft hyphens' invisibility (they show as `-`).
fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{FB00}' => out.push_str("ff"),
            '\u{FB01}' => out.push_str("fi"),
            '\u{FB02}' => out.push_str("fl"),
            '\u{FB03}' => out.push_str("ffi"),
            '\u{FB04}' => out.push_str("ffl"),
            '\u{FB05}' | '\u{FB06}' => out.push_str("st"),
            '\u{AD}' => out.push('-'),
            '\u{FEFF}' | '\u{200B}' => {}
            c if c.is_whitespace() => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

fn overlap(a: (f32, f32), b: (f32, f32)) -> f32 {
    a.1.min(b.1) - a.0.max(b.0)
}

fn shares_baseline(a: (f32, f32), b: (f32, f32)) -> bool {
    let smaller = (a.1 - a.0).min(b.1 - b.0).max(0.01);
    overlap(a, b) >= BASELINE_OVERLAP * smaller
}

/// A run of glyphs (indices) in drawing order.
struct Fragment {
    glyphs: Vec<usize>,
    angle: i32,
    dir: (f32, f32),
    a: (f32, f32),
    b: (f32, f32),
    size: f32,
}

fn fragments(glyphs: &[Glyph]) -> Vec<Fragment> {
    let mut out: Vec<Fragment> = Vec::new();
    for (ix, g) in glyphs.iter().enumerate() {
        if let Some(f) = out.last_mut()
            && same_angle(f.angle, g.angle)
        {
            let (ga, gb) = span(f.dir, &g.quad);
            let last = &glyphs[*f.glyphs.last().unwrap_or(&ix)];
            let last_a = span(f.dir, &last.quad).0;
            let size = f.size.min(g.size);
            let gap = ga.0 - last_a.1;
            if shares_baseline(f.b, gb) && gap >= -BACKTRACK * size && gap <= LINE_GAP * size {
                f.glyphs.push(ix);
                f.a = (f.a.0.min(ga.0), f.a.1.max(ga.1));
                f.b = (f.b.0.min(gb.0), f.b.1.max(gb.1));
                f.size = f.size.max(g.size);
                continue;
            }
        }
        out.push(Fragment {
            glyphs: vec![ix],
            angle: g.angle,
            dir: g.dir,
            a: g.a,
            b: g.b,
            size: g.size,
        });
    }
    out
}

/// Fragments that share a baseline, ordered along the line.
struct Line {
    fragments: Vec<Fragment>,
    angle: i32,
    dir: (f32, f32),
    a: (f32, f32),
    b: (f32, f32),
    size: f32,
}

fn lines(mut fragments: Vec<Fragment>) -> Vec<Line> {
    fragments.sort_by(|x, y| {
        x.angle
            .cmp(&y.angle)
            .then((x.b.0 + x.b.1).total_cmp(&(y.b.0 + y.b.1)))
            .then(x.a.0.total_cmp(&y.a.0))
    });
    let mut out: Vec<Line> = Vec::new();
    for f in fragments {
        let centre = (f.b.0 + f.b.1) / 2.0;
        let mut target = None;
        for (ix, line) in out.iter().enumerate().rev() {
            if !same_angle(line.angle, f.angle) {
                break;
            }
            let line_centre = (line.b.0 + line.b.1) / 2.0;
            if centre - line_centre > 2.0 * line.size.max(f.size) {
                break;
            }
            if !shares_baseline(line.b, f.b) {
                continue;
            }
            let size = line.size.min(f.size);
            let fits = line.fragments.iter().all(|other| {
                let gap_after = f.a.0 - other.a.1;
                let gap_before = other.a.0 - f.a.1;
                gap_after >= -BACKTRACK * size || gap_before >= -BACKTRACK * size
            });
            let near = line.fragments.iter().any(|other| {
                let gap = (f.a.0 - other.a.1).max(other.a.0 - f.a.1);
                gap <= LINE_GAP * size
            });
            if fits && near {
                target = Some(ix);
                break;
            }
        }
        match target {
            Some(ix) => {
                let line = &mut out[ix];
                line.a = (line.a.0.min(f.a.0), line.a.1.max(f.a.1));
                line.b = (line.b.0.min(f.b.0), line.b.1.max(f.b.1));
                line.size = line.size.max(f.size);
                line.fragments.push(f);
            }
            None => out.push(Line {
                angle: f.angle,
                dir: f.dir,
                a: f.a,
                b: f.b,
                size: f.size,
                fragments: vec![f],
            }),
        }
    }
    for line in &mut out {
        line.fragments.sort_by(|x, y| x.a.0.total_cmp(&y.a.0));
    }
    out
}

/// Line indices in reading order.
fn order(glyphs: &[Glyph], lines: &[Line]) -> Vec<usize> {
    // The direction carrying the most text reads first.
    let mut weight: Vec<(i32, usize)> = Vec::new();
    for g in glyphs {
        match weight.iter_mut().find(|(a, _)| same_angle(*a, g.angle)) {
            Some((_, n)) => *n += 1,
            None => weight.push((g.angle, 1)),
        }
    }
    weight.sort_by(|x, y| y.1.cmp(&x.1).then(x.0.cmp(&y.0)));
    let mut placed = vec![false; lines.len()];
    let mut out = Vec::with_capacity(lines.len());
    for (angle, _) in weight {
        let group: Vec<usize> = (0..lines.len())
            .filter(|&l| !placed[l] && same_angle(lines[l].angle, angle))
            .collect();
        if group.is_empty() {
            continue;
        }
        // Lines in other directions are close enough to share this frame.
        let dir = lines[group[0]].dir;
        let boxes: Vec<FrameBox> = group
            .iter()
            .map(|&lx| {
                let mut a = (f32::INFINITY, f32::NEG_INFINITY);
                let mut b = a;
                for &gx in lines[lx].fragments.iter().flat_map(|f| &f.glyphs) {
                    let (ga, gb) = span(dir, &glyphs[gx].quad);
                    a = (a.0.min(ga.0), a.1.max(ga.1));
                    b = (b.0.min(gb.0), b.1.max(gb.1));
                }
                (a, b)
            })
            .collect();
        for i in reading_order(&boxes) {
            placed[group[i]] = true;
            out.push(group[i]);
        }
    }
    out.extend((0..lines.len()).filter(|&l| !placed[l]));
    out
}

/// Breuel's partial order on boxes (`a` along lines, `b` across them),
/// topologically sorted; ties and cycles break top-first, then start-first.
pub(crate) fn reading_order(boxes: &[FrameBox]) -> Vec<usize> {
    let n = boxes.len();
    let by_position = |x: &usize, y: &usize| {
        let (bx, by) = (&boxes[*x], &boxes[*y]);
        bx.1.0.total_cmp(&by.1.0).then(bx.0.0.total_cmp(&by.0.0))
    };
    let mut order: Vec<usize> = (0..n).collect();
    if n > MAX_ORDERED_LINES {
        order.sort_by(by_position);
        return order;
    }
    const TOL: f32 = 0.5;
    let mut before = vec![Vec::new(); n];
    let mut indegree = vec![0usize; n];
    for i in 0..n {
        for j in 0..n {
            if i == j {
                continue;
            }
            let (x, y) = (&boxes[i], &boxes[j]);
            let narrower = (x.0.1 - x.0.0).min(y.0.1 - y.0.0).max(0.01);
            let precedes = if overlap(x.0, y.0) > (0.1 * narrower).min(TOL * 4.0) {
                // Rule 1: overlapping along the line, earlier across.
                x.1.0 < y.1.0 || (x.1.0 == y.1.0 && i < j)
            } else if x.0.1 <= y.0.0 + TOL {
                // Rule 2: entirely before along the line, unless a box
                // between them across the lines spans both.
                let (upper, lower) = if x.1.0 <= y.1.0 { (x, y) } else { (y, x) };
                !(0..n).any(|k| {
                    if k == i || k == j {
                        return false;
                    }
                    let c = &boxes[k];
                    c.1.0 >= upper.1.1 - TOL
                        && c.1.1 <= lower.1.0 + TOL
                        && overlap(c.0, x.0) > 0.0
                        && overlap(c.0, y.0) > 0.0
                })
            } else {
                false
            };
            if precedes {
                before[i].push(j);
                indegree[j] += 1;
            }
        }
    }
    order.sort_by(by_position);
    let mut done = vec![false; n];
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        // The first box (by position) with nothing left before it; on a
        // cycle, the first remaining box.
        let next = order
            .iter()
            .copied()
            .find(|&i| !done[i] && indegree[i] == 0)
            .or_else(|| order.iter().copied().find(|&i| !done[i]));
        let Some(next) = next else { break };
        done[next] = true;
        out.push(next);
        for &j in &before[next] {
            indegree[j] = indegree[j].saturating_sub(1);
        }
    }
    out
}

fn emit(glyphs: &[Glyph], lines: &[Line], order: &[usize]) -> PageText {
    let mut page = PageText::default();
    let push = |page: &mut PageText, c: char, rect: Rect, kind: CharKind| {
        page.chars.push(TextChar {
            byte: page.text.len() as u32,
            rect,
            kind,
        });
        page.text.push(c);
    };
    for &lx in order {
        let line = &lines[lx];
        let dir = line.dir;
        let ink = line.fragments.iter().flat_map(|f| &f.glyphs);
        if ink.clone().all(|&gx| glyphs[gx].text.is_empty()) {
            continue;
        }
        if let Some(last) = page.lines.last() {
            let edge = page.chars[last.chars.end - 1].rect;
            let edge = if last.dir.0.abs() >= last.dir.1.abs() {
                let x = if last.dir.0 >= 0.0 { edge.x1 } else { edge.x0 };
                Rect {
                    x0: x,
                    x1: x,
                    ..edge
                }
            } else {
                let y = if last.dir.1 >= 0.0 { edge.y1 } else { edge.y0 };
                Rect {
                    y0: y,
                    y1: y,
                    ..edge
                }
            };
            push(&mut page, '\n', edge, CharKind::Break);
        }
        let start = page.chars.len();
        // The previous glyph, placeholder or not, measures the gap.
        let mut prev: Option<(Span, Span, &Glyph)> = None;
        for &gx in ink {
            let g = &glyphs[gx];
            let (ga, gb) = span(dir, &g.quad);
            if let Some((pa, pb, p)) = prev
                && !g.text.is_empty()
                && page.chars.len() > start
                && (p.space_after || ga.0 - pa.1 > SPACE_GAP * p.size.min(g.size))
            {
                let b = (pb.0.min(gb.0), pb.1.max(gb.1));
                let rect = unframe(dir, (pa.1, ga.0.max(pa.1)), b);
                push(&mut page, ' ', rect, CharKind::Space);
            }
            let n = g.text.chars().count() as f32;
            let width = ga.1 - ga.0;
            for (k, c) in g.text.chars().enumerate() {
                let a = (
                    ga.0 + width * k as f32 / n,
                    ga.0 + width * (k + 1) as f32 / n,
                );
                push(&mut page, c, unframe(dir, a, gb), CharKind::Glyph);
            }
            prev = Some((ga, gb, g));
        }
        let chars = start..page.chars.len();
        let rect = page.chars[chars.clone()]
            .iter()
            .map(|c| c.rect)
            .reduce(Rect::union)
            .unwrap_or_default();
        page.lines.push(TextLine { chars, rect, dir });
    }
    page
}

#[cfg(test)]
#[path = "tests/text.rs"]
mod tests;
