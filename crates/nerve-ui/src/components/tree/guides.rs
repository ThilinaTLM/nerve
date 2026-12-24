//! Pure geometry for the tree's decoration layer: indent guides, ported from
//! Zed's `ui::indent_guides` (`compute_indent_guides`), and the sticky
//! ancestor rows, a simpler take on Zed's `sticky_items` that reads the
//! model's parent links instead of inferring ancestors from depths.

/// One vertical guide: it runs beside rows `start..start + len` at indent
/// level `x`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Guide {
    pub x: usize,
    pub start: usize,
    pub len: usize,
    /// The guide goes on past the last row of `depths` (the row after it is
    /// still deeper than the guide).
    pub continues_offscreen: bool,
}

/// The guides for rows with the given indent `depths`, the first of which is
/// row `offset`. With `includes_trailing_indent` the last depth is only a
/// look-ahead past the visible rows: it closes guides but is not drawn.
pub fn indent_guides(
    depths: &[usize],
    offset: usize,
    includes_trailing_indent: bool,
) -> Vec<Guide> {
    let mut guides = Vec::new();
    let mut stack: Vec<Guide> = Vec::new();
    for (row, &depth) in depths.iter().enumerate() {
        if includes_trailing_indent && row + 1 == depths.len() {
            continue;
        }
        let current_row = row + offset;
        let current_depth = stack.len();
        if depth < current_depth {
            for _ in 0..current_depth - depth {
                guides.extend(stack.pop());
            }
        } else {
            for x in current_depth..depth {
                stack.push(Guide {
                    x,
                    start: current_row,
                    len: 0,
                    continues_offscreen: false,
                });
            }
        }
        for guide in &mut stack {
            guide.len = current_row - guide.start + 1;
        }
    }
    guides.extend(stack);
    if includes_trailing_indent && let Some(&last) = depths.last() {
        for guide in &mut guides {
            if guide.start + guide.len == offset + depths.len().saturating_sub(1) {
                guide.continues_offscreen = guide.x < last;
            }
        }
    }
    guides
}

/// A sticky ancestor row and where it sits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sticky {
    pub row: usize,
    /// Top edge, in rows below the top of the list. At most its slot in the
    /// stack; less while the end of its subtree pushes it up.
    pub top: f32,
}

/// The ancestors that stay pinned to the top of the list: the ancestor
/// chain of the first row in view, outermost first (at most `cap`, the
/// innermost ones), each pinned to its slot in the stack.
///
/// `scroll_rows` is the scroll position in (fractional) rows;
/// `ancestors(row)` gives a row's chain and `end(row)` one past its subtree.
/// A pinned row slides up as the end of its subtree scrolls by, as in Zed's
/// sticky items, so a folder never hangs below its last child.
pub fn sticky_rows(
    scroll_rows: f32,
    row_count: usize,
    cap: usize,
    ancestors: impl Fn(usize) -> Vec<usize>,
    end: impl Fn(usize) -> usize,
) -> Vec<Sticky> {
    if row_count == 0 || cap == 0 {
        return Vec::new();
    }
    let first = (scroll_rows.max(0.0).floor() as usize).min(row_count - 1);
    let mut chain = ancestors(first);
    if chain.len() > cap {
        chain.drain(..chain.len() - cap);
    }
    chain
        .into_iter()
        .enumerate()
        .map(|(slot, row)| Sticky {
            row,
            top: (slot as f32).min(end(row) as f32 - 1.0 - scroll_rows),
        })
        .collect()
}

#[cfg(test)]
#[path = "tests/guides.rs"]
mod tests;
