use super::*;
use nerve_client::contracts::{EventTreeNode, EventTreeNodeType};

/// One message per entry, following the entry it names.
fn tree(parents: &[Option<usize>]) -> Branches {
    Branches::new(
        (parents.iter().enumerate())
            .map(|(ix, parent)| EventTreeNode {
                id: ix.to_string(),
                previous_event_id: parent.map(|p| p.to_string()),
                type_: EventTreeNodeType::UserMessage,
                text: ix.to_string(),
                tool_calls: 0,
                created_at: "2026-10-10T00:00:00Z".into(),
            })
            .collect(),
    )
}

fn place(tree: &Branches, here: usize, unfolded: &[usize], picked: Option<usize>) -> Vec<Item> {
    let shown = Shown {
        here: Some(here),
        picked,
        unfolded: &unfolded.iter().copied().collect(),
    };
    layout(tree, &shown)
}

fn at(items: &[Item], card: usize) -> &Item {
    (items.iter())
        .find(|i| i.card == card && i.folded == 0)
        .unwrap()
}

#[test]
fn the_longest_line_goes_straight_down_and_nothing_overlaps() {
    // 0 forks into 1, 2 and 3; 3 goes on to 4, which forks into 5 and 6-7.
    let t = tree(&[
        None,
        Some(0),
        Some(0),
        Some(0),
        Some(3),
        Some(4),
        Some(4),
        Some(6),
    ]);
    let items = place(&t, 7, &[], None);
    let trunk = at(&items, 0).x;
    for card in [3, 4, 6, 7] {
        assert_eq!(at(&items, card).x, trunk, "card {card}");
    }
    assert!([1, 2, 5].iter().all(|card| at(&items, *card).x != trunk));
    // On both sides of it.
    assert_ne!(at(&items, 1).x < trunk, at(&items, 2).x < trunk);
    for (i, a) in items.iter().enumerate() {
        assert!(a.x >= 0.);
        for b in &items[i + 1..] {
            assert!((a.x - b.x).abs() >= WIDTH || (a.y - b.y).abs() >= HEIGHT);
        }
    }
    // Switching moves nothing.
    assert_eq!(items, place(&t, 1, &[], None));
}

#[test]
fn a_long_stretch_folds_until_opened_or_picked() {
    let line: Vec<_> = (0..10usize).map(|ix| ix.checked_sub(1)).collect();
    let t = tree(&line);
    let boxes = |items: Vec<Item>| -> Vec<_> { items.iter().map(|i| (i.card, i.folded)).collect() };
    assert_eq!(
        boxes(place(&t, 9, &[], None)),
        [(0, 0), (1, 7), (8, 0), (9, 0)]
    );
    assert_eq!(place(&t, 9, &[1], None).len(), 10);
    assert_eq!(place(&t, 9, &[], Some(4)).len(), 10);
    // Where the conversation is always shows.
    assert!(boxes(place(&t, 5, &[], None)).contains(&(5, 0)));
}

#[test]
fn several_first_messages_stand_side_by_side() {
    let items = place(&tree(&[None, None, Some(1)]), 2, &[], None);
    assert_eq!(at(&items, 0).y, at(&items, 1).y);
    assert_ne!(at(&items, 0).x, at(&items, 1).x);
    assert!(at(&items, 0).parent.is_none());
}

/// Your messages and their replies in turn, `turns` of each.
fn talk(turns: usize) -> Branches {
    Branches::new(
        (0..turns * 2)
            .map(|ix| EventTreeNode {
                id: ix.to_string(),
                previous_event_id: ix.checked_sub(1).map(|p| p.to_string()),
                type_: match ix % 2 {
                    0 => EventTreeNodeType::UserMessage,
                    _ => EventTreeNodeType::AssistantMessage,
                },
                text: ix.to_string(),
                tool_calls: 0,
                created_at: "2026-10-10T00:00:00Z".into(),
            })
            .collect(),
    )
}

#[test]
fn a_fold_keeps_each_message_with_its_reply() {
    let boxes = |items: Vec<Item>| -> Vec<_> { items.iter().map(|i| (i.card, i.folded)).collect() };
    let t = talk(8);
    let ends = [(0, 0), (1, 0), (2, 12), (14, 0), (15, 0)];
    assert_eq!(boxes(place(&t, 15, &[], None)), ends);
    // Waiting for the reply to the last message, or back at a message.
    let folds = boxes(place(&t, 14, &[], None));
    assert_eq!(
        folds,
        [(0, 0), (1, 0), (2, 10), (12, 0), (13, 0), (14, 0), (15, 0)]
    );
    // A short conversation shows everything.
    assert_eq!(place(&talk(4), 7, &[], None).len(), 8);
}

#[test]
fn a_compaction_shows_between_folds() {
    let node = |ix: usize, type_| EventTreeNode {
        id: ix.to_string(),
        previous_event_id: ix.checked_sub(1).map(|p| p.to_string()),
        type_,
        text: ix.to_string(),
        tool_calls: 0,
        created_at: "2026-10-10T00:00:00Z".into(),
    };
    // Eight turns, a compaction, eight turns.
    let t = Branches::new(
        (0..33)
            .map(|ix| match ix {
                16 => node(ix, EventTreeNodeType::Compaction),
                _ if (ix < 16) == (ix % 2 == 0) => node(ix, EventTreeNodeType::UserMessage),
                _ => node(ix, EventTreeNodeType::AssistantMessage),
            })
            .collect(),
    );
    let items = place(&t, 32, &[], None);
    let boxes: Vec<_> = items.iter().map(|i| (i.card, i.folded)).collect();
    assert_eq!(
        boxes,
        [
            (0, 0),
            (1, 0),
            (2, 12),
            (14, 0),
            (15, 0),
            (16, 0),
            (17, 0),
            (18, 0),
            (19, 12),
            (31, 0),
            (32, 0)
        ]
    );
    assert_eq!(at(&items, 16).height, COMPACTION_HEIGHT);
    assert_eq!(items[5].y - items[4].y - items[4].height, REPLY_GAP);

    // Beside another branch it starts level with it.
    let mut other = node(3, EventTreeNodeType::UserMessage);
    other.previous_event_id = Some("1".into());
    let t = Branches::new(vec![
        node(0, EventTreeNodeType::UserMessage),
        node(1, EventTreeNodeType::AssistantMessage),
        node(2, EventTreeNodeType::Compaction),
        other,
    ]);
    let items = place(&t, 2, &[], None);
    assert_eq!(at(&items, 2).y, at(&items, 3).y);
}

#[test]
fn a_reply_is_closer_to_its_message_than_the_next_message() {
    let items = place(&talk(2), 3, &[], None);
    let gap = |ix: usize| items[ix + 1].y - items[ix].y - items[ix].height;
    assert_eq!((items[0].y, gap(0), gap(1)), (0., REPLY_GAP, GAP_Y));
}
