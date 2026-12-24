use super::*;

fn pos(row: usize, slot: u32, at: usize) -> Pos {
    Pos::new(row, slot, at)
}

#[test]
fn positions_order_by_row_then_slot_then_offset() {
    assert!(pos(1, 0, 90) < pos(2, 0, 0));
    assert!(pos(1, 0, 90) < pos(1, 1, 0));
    assert!(pos(1, 1, 3) < pos(1, 1, 4));
}

#[test]
fn a_selection_is_ordered_whichever_way_it_was_dragged() {
    let rank = |k: &&str| ["a", "b", "c"].iter().position(|r| r == k);
    let anchor = Anchor {
        row: "c",
        slot: 0,
        at: 4,
    };
    let head = Anchor {
        row: "a",
        slot: 0,
        at: 7,
    };
    let selection = Selection { anchor, head };
    assert_eq!(selection.range(&rank), Some(pos(0, 0, 7)..pos(2, 0, 4)));
}

#[test]
fn an_empty_selection_or_a_missing_row_has_no_range() {
    let rank = |k: &&str| (*k == "a").then_some(0);
    let at = |row, at| Anchor { row, slot: 0, at };
    let empty = Selection {
        anchor: at("a", 3),
        head: at("a", 3),
    };
    assert_eq!(empty.range(&rank), None);
    let gone = Selection {
        anchor: at("a", 3),
        head: at("b", 1),
    };
    assert_eq!(gone.range(&rank), None);
}

#[test]
fn a_range_slices_each_text_it_touches() {
    let range = pos(1, 0, 5)..pos(3, 0, 8);
    // Before, at the start, between, at the end and after.
    assert_eq!(local_range(&range, 0, 0), None);
    assert_eq!(local_range(&range, 1, 0), Some(5..usize::MAX));
    assert_eq!(local_range(&range, 2, 7), Some(0..usize::MAX));
    assert_eq!(local_range(&range, 3, 0), Some(0..8));
    assert_eq!(local_range(&range, 4, 0), None);
    // A later slot of the first row is entirely inside.
    assert_eq!(local_range(&range, 1, 2), Some(0..usize::MAX));
    // Both ends in one text.
    let within = pos(1, 0, 2)..pos(1, 0, 6);
    assert_eq!(local_range(&within, 1, 0), Some(2..6));
    // The end sits at the start of its text: nothing of it is selected.
    let touching = pos(0, 0, 1)..pos(1, 0, 0);
    assert_eq!(local_range(&touching, 1, 0), None);
}

#[test]
fn units_around_an_index() {
    let text = "let x = 1;\nfoo bar";
    assert_eq!(unit_range(text, 4, Unit::Char, TextKind::Code), 4..4);
    assert_eq!(unit_range(text, 12, Unit::Word, TextKind::Code), 11..14);
    assert_eq!(unit_range(text, 12, Unit::Block, TextKind::Code), 11..18);
    assert_eq!(unit_range(text, 12, Unit::Block, TextKind::Prose), 0..18);
    assert_eq!(unit_range(text, 99, Unit::Block, TextKind::Code), 11..18);
}

#[test]
fn dragging_by_unit_keeps_the_origin_selected() {
    let origin = pos(1, 0, 10)..pos(1, 0, 15);
    // Forward: from the origin's start to the end of the unit under the pointer.
    let forward = pos(2, 0, 0)..pos(2, 0, 4);
    assert_eq!(
        extend_unit(&origin, &forward),
        (pos(1, 0, 10), pos(2, 0, 4))
    );
    // Backward: from the origin's end to the start of that unit.
    let backward = pos(0, 0, 3)..pos(0, 0, 8);
    assert_eq!(
        extend_unit(&origin, &backward),
        (pos(1, 0, 15), pos(0, 0, 3))
    );
    // Within the origin: the origin itself.
    assert_eq!(
        extend_unit(&origin, &origin),
        (pos(1, 0, 10), pos(1, 0, 15))
    );
}
