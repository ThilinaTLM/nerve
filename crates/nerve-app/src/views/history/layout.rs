//! Where each card of the graph goes. A branch's longest line runs straight
//! down; what splits off takes the nearest free column on either side. That
//! depends on the tree alone, so switching branches moves nothing.

use std::collections::HashSet;

use crate::branches::{Branches, CardKind};

/// Sizes at 100%, in logical pixels.
pub const WIDTH: f32 = 248.;
/// The height of a message of yours, and of a reply.
pub const HEIGHT: f32 = 56.;
pub const REPLY_HEIGHT: f32 = 90.;
/// The height of a compaction: one line.
pub const COMPACTION_HEIGHT: f32 = 36.;
pub const GAP_X: f32 = 24.;
pub const GAP_Y: f32 = 44.;
/// A reply stays close to the message it answers, a compaction to what it
/// summarised.
pub const REPLY_GAP: f32 = 18.;
/// The height of a folded run of messages.
pub const FOLD_HEIGHT: f32 = 26.;
/// A run is folded from this many messages on, replies included.
const FOLD_FROM: usize = 6;

/// A box of the graph: a card, or a folded run.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// The card, or the first one of the run.
    pub card: usize,
    /// Cards folded into this box; 0 for a card.
    pub folded: usize,
    /// The box above, by position in the list.
    pub parent: Option<usize>,
    pub x: f32,
    pub y: f32,
    pub height: f32,
}

/// What the reader opened or stands on.
pub struct Shown<'a> {
    /// The card the conversation is at.
    pub here: Option<usize>,
    pub picked: Option<usize>,
    /// Runs the reader opened, by their first card.
    pub unfolded: &'a HashSet<usize>,
}

/// A line of cards to place, below `parent` or at the top.
struct Line {
    start: usize,
    parent: Option<usize>,
    top: f32,
    /// The column it splits off from, and to which side (0: either).
    from: i32,
    side: i32,
}

pub fn layout(tree: &Branches, shown: &Shown) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    let mut taken: Vec<(i32, f32, f32)> = Vec::new();
    // The last one is next: the largest root, then the lowest forks first, so
    // an upper branch goes around the lower ones.
    let mut roots = tree.roots().to_vec();
    roots.sort_by_key(|root| (tree.cards()[*root].size, *root));
    let mut waiting: Vec<Line> = (roots.into_iter())
        .map(|start| Line {
            start,
            parent: None,
            top: -GAP_Y,
            from: 0,
            side: 0,
        })
        .collect();
    while let Some(line) = waiting.pop() {
        let cards = longest(tree, line.start);
        let rows = fold(tree, &cards, shown);
        let kind = |card: usize| tree.cards()[card].kind;
        let height = |card: usize, folded: usize| match (folded, kind(card)) {
            (1.., _) => FOLD_HEIGHT,
            (0, CardKind::Message) => HEIGHT,
            (0, CardKind::Reply) => REPLY_HEIGHT,
            (0, CardKind::Compaction) => COMPACTION_HEIGHT,
        };
        let gap = |card: usize| match kind(card) {
            CardKind::Message => GAP_Y,
            // Level with the branches beside it, so no line to them runs
            // behind it.
            CardKind::Compaction
                if (tree.cards()[card].parent)
                    .is_some_and(|parent| tree.cards()[parent].children.len() > 1) =>
            {
                GAP_Y
            }
            CardKind::Reply | CardKind::Compaction => REPLY_GAP,
        };
        // `line.top` is the end of the box above; the first gap counts too.
        let bottom = line.top
            + (rows.iter())
                .map(|(card, folded)| gap(*card) + height(*card, *folded))
                .sum::<f32>();
        let free = |column: i32| {
            !(taken.iter()).any(|(c, a, b)| *c == column && line.top < *b && bottom > *a)
        };
        let column = if items.is_empty() {
            0
        } else {
            (1..)
                .flat_map(|step| match line.side {
                    0 => [line.from - step, line.from + step],
                    side => [line.from + side * step; 2],
                })
                .find(|column| free(*column))
                .unwrap_or(line.from)
        };
        taken.push((column, line.top, bottom));
        let side = match line.side {
            0 => (column - line.from).signum(),
            side => side,
        };
        let (mut y, mut above) = (line.top, line.parent);
        for (card, folded) in rows {
            y += gap(card);
            items.push(Item {
                card,
                folded,
                parent: above,
                x: column as f32,
                y,
                height: height(card, folded),
            });
            above = Some(items.len() - 1);
            y += height(card, folded);
            if folded == 0 {
                let others = (tree.cards()[card].children.iter()).filter(|c| !cards.contains(c));
                waiting.extend(others.map(|start| Line {
                    start: *start,
                    parent: above,
                    top: y,
                    from: column,
                    side,
                }));
            }
        }
    }
    let left = items.iter().map(|i| i.x).fold(0., f32::min);
    for item in &mut items {
        item.x = (item.x - left) * (WIDTH + GAP_X);
    }
    items
}

/// The width and height of the graph.
pub fn extent(items: &[Item]) -> (f32, f32) {
    items.iter().fold((0., 0.), |(w, h): (f32, f32), i| {
        (w.max(i.x + WIDTH), h.max(i.y + i.height))
    })
}

/// From `start` down, always into the branch with the most messages.
fn longest(tree: &Branches, start: usize) -> Vec<usize> {
    let mut line = vec![start];
    let next = |card: usize| {
        (tree.cards()[card].children.iter().copied())
            .max_by_key(|child| (tree.cards()[*child].size, *child))
    };
    while let Some(card) = next(line[line.len() - 1]) {
        line.push(card);
    }
    line
}

/// The boxes of a line. Of a stretch without forks only the ends stay, each
/// message together with its reply. Compactions always show.
fn fold(tree: &Branches, line: &[usize], shown: &Shown) -> Vec<(usize, usize)> {
    let plain = |ix: usize| {
        (line.get(ix)).is_some_and(|card| {
            let at = &tree.cards()[*card];
            at.children.len() == 1 && at.kind != CardKind::Compaction && Some(*card) != shown.here
        })
    };
    let inner = |ix: usize| ix > 0 && plain(ix - 1) && plain(ix) && plain(ix + 1);
    let mut rows = Vec::new();
    let mut ix = 0;
    let reply = |ix: usize| {
        line.get(ix)
            .is_some_and(|c| tree.cards()[*c].kind == CardKind::Reply)
    };
    while ix < line.len() {
        let mut run = match reply(ix) {
            true => 0,
            false => (ix..line.len()).take_while(|ix| inner(*ix)).count(),
        };
        if run > 0 && reply(ix + run) {
            run -= 1;
        }
        let hidden = &line[ix..ix + run];
        if run >= FOLD_FROM
            && !shown.unfolded.contains(&line[ix])
            && !shown.picked.is_some_and(|card| hidden.contains(&card))
        {
            rows.push((line[ix], run));
            ix += run;
        } else {
            let shown = run.max(1);
            rows.extend(line[ix..ix + shown].iter().map(|card| (*card, 0)));
            ix += shown;
        }
    }
    rows
}

#[cfg(test)]
#[path = "tests/layout.rs"]
mod tests;
