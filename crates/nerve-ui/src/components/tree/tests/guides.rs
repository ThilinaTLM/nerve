use super::*;

fn g(x: usize, start: usize, len: usize, continues_offscreen: bool) -> Guide {
    Guide {
        x,
        start,
        len,
        continues_offscreen,
    }
}

fn sorted(mut guides: Vec<Guide>) -> Vec<Guide> {
    guides.sort_by_key(|g| (g.x, g.start));
    guides
}

#[test]
fn guides_follow_nesting() {
    assert_eq!(
        sorted(indent_guides(&[0, 1, 2, 2, 1, 0], 0, false)),
        vec![g(0, 1, 4, false), g(1, 2, 2, false)]
    );
    assert_eq!(
        sorted(indent_guides(&[2, 2, 2, 1, 1], 0, false)),
        vec![g(0, 0, 5, false), g(1, 0, 3, false)]
    );
    assert_eq!(
        sorted(indent_guides(&[1, 2, 3, 2, 1], 0, false)),
        vec![g(0, 0, 5, false), g(1, 1, 3, false), g(2, 2, 1, false)]
    );
}

#[test]
fn the_trailing_row_closes_guides_without_drawing() {
    assert_eq!(
        sorted(indent_guides(&[0, 1, 0], 0, true)),
        vec![g(0, 1, 1, false)]
    );
    // Still deeper after the visible rows: the guide goes on.
    assert_eq!(
        sorted(indent_guides(&[0, 1, 1], 0, true)),
        vec![g(0, 1, 1, true)]
    );
    assert_eq!(
        sorted(indent_guides(&[0, 1, 2], 0, true)),
        vec![g(0, 1, 1, true)]
    );
}

#[test]
fn guides_start_at_the_window_offset() {
    assert_eq!(
        sorted(indent_guides(&[1, 1, 0], 10, false)),
        vec![g(0, 10, 2, false)]
    );
}

/// a (0)
///   b (1)
///     c (2)
///     d (2)
///   e (1)
/// f (0)
fn parents() -> (Vec<Option<usize>>, Vec<usize>) {
    (
        vec![None, Some(0), Some(1), Some(1), Some(0), None],
        vec![5, 4, 3, 4, 5, 6],
    )
}

fn sticky(scroll: f32, cap: usize) -> Vec<Sticky> {
    let (parent, end) = parents();
    let ancestors = |row: usize| {
        let mut chain = Vec::new();
        let mut cur = parent[row];
        while let Some(p) = cur {
            chain.push(p);
            cur = parent[p];
        }
        chain.reverse();
        chain
    };
    sticky_rows(scroll, parent.len(), cap, ancestors, |r| end[r])
}

#[test]
fn nothing_sticks_at_the_top_level() {
    assert!(sticky(0.0, 8).is_empty());
    assert!(sticky(5.0, 8).is_empty());
}

#[test]
fn ancestors_of_the_first_row_stick() {
    // c is the first row: a and b stick over it.
    let s = sticky(2.0, 8);
    assert_eq!(s.iter().map(|s| s.row).collect::<Vec<_>>(), vec![0, 1]);
    assert_eq!(s[0].top, 0.0);
    assert_eq!(s[1].top, 1.0);
}

#[test]
fn a_pinned_row_slides_up_as_its_subtree_ends() {
    // Scrolled so d (row 3) is the first row: a and b stick, but b's
    // subtree ends after d, so b rides up with it.
    let s = sticky(3.0, 8);
    assert_eq!(s.iter().map(|s| s.row).collect::<Vec<_>>(), vec![0, 1]);
    assert_eq!(s[1].top, 0.0);
    let s = sticky(3.5, 8);
    assert!(s[1].top < 0.0);
}

#[test]
fn the_stack_keeps_the_innermost_ancestors_when_capped() {
    let s = sticky(2.0, 1);
    assert_eq!(s.iter().map(|s| s.row).collect::<Vec<_>>(), vec![1]);
}
