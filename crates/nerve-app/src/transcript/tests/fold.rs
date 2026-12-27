//! Ports `tool-fold.test.ts` (folding and pacing) and covers the projection
//! of transcript changes onto the shown rows.

use super::*;

/// A node of the web tests: `user`, `reply`, `call`, `thought`, `waiting`.
#[derive(Clone)]
struct N {
    key: RowKey,
    class: NodeClass,
}

fn key(name: &str) -> RowKey {
    RowKey::Event {
        event_id: name.to_string(),
        index: 0,
    }
}

fn user(name: &str) -> N {
    N {
        key: key(name),
        class: NodeClass::User,
    }
}
fn reply(name: &str) -> N {
    N {
        key: key(name),
        class: NodeClass::Other,
    }
}
fn call(name: &str) -> N {
    N {
        key: key(name),
        class: NodeClass::Tool { foldable: true },
    }
}
/// A call in flight, a draft or an interactive tool.
fn unfoldable_call(name: &str) -> N {
    N {
        key: key(name),
        class: NodeClass::Tool { foldable: false },
    }
}
fn thought(name: &str) -> N {
    N {
        key: key(name),
        class: NodeClass::Thinking { done: true },
    }
}
fn live_thought(name: &str) -> N {
    N {
        key: key(name),
        class: NodeClass::Thinking { done: false },
    }
}

fn nodes(list: &[N]) -> Vec<Node<'_>> {
    list.iter()
        .map(|n| Node {
            key: &n.key,
            class: n.class,
        })
        .collect()
}

fn name(key: &RowKey) -> String {
    match key {
        RowKey::Event { event_id, .. } => event_id.clone(),
        other => other.id_string(),
    }
}

fn shape(list: &[N], slots: &[Slot]) -> Vec<String> {
    slots
        .iter()
        .map(|slot| match slot {
            Slot::Row(ix) => name(&list[*ix].key),
            Slot::Fold(members) => format!(
                "fold({})",
                members
                    .iter()
                    .map(|ix| name(&list[*ix].key))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        })
        .collect()
}

fn fold_with(list: &[N], keep: usize, stay: &[&str]) -> Vec<String> {
    let stay: HashSet<RowKey> = stay.iter().map(|s| key(s)).collect();
    shape(list, &fold_tool_activity(&nodes(list), keep, &stay))
}

fn live(folder: &mut LiveFolder, list: &[N], running: bool, now: i64) -> (Vec<String>, LiveFold) {
    let fold = folder.fold(&nodes(list), running, now);
    (shape(list, &fold.slots), fold)
}

#[test]
fn earlier_turns_fold_the_calls_and_reasoning_between_messages() {
    let list = [
        user("u1"),
        thought("t1"),
        call("c1"),
        call("c2"),
        reply("a1"),
        unfoldable_call("ask"),
        call("c3"),
        user("u2"),
    ];
    assert_eq!(
        fold_with(&list, 0, &[]),
        ["u1", "fold(t1,c1,c2)", "a1", "ask", "fold(c3)", "u2"]
    );
}

#[test]
fn the_latest_turn_keeps_its_recent_calls_and_folds_older_ones_into_a_stable_group() {
    let turn = vec![
        user("u1"),
        call("c1"),
        call("c2"),
        call("c3"),
        thought("t1"),
    ];
    assert_eq!(fold_with(&turn, 3, &[]), ["u1", "c1", "c2", "c3", "t1"]);

    let mut grown = turn.clone();
    grown.extend([call("c4"), call("c5")]);
    assert_eq!(
        fold_with(&grown, 3, &[]),
        ["u1", "fold(c1,c2)", "c3", "t1", "c4", "c5"]
    );
    // The group keeps its key while calls join it.
    assert_eq!(fold_key(&key("c1")).id_string(), "fold:event:c1:0");
}

#[test]
fn the_recent_window_spans_turns_a_new_prompt_folds_nothing() {
    let mut list = vec![
        user("u0"),
        call("old"),
        call("c0"),
        reply("r0"),
        user("u1"),
        thought("t1"),
        call("c1"),
    ];
    assert_eq!(
        fold_with(&list, 3, &[]),
        ["u0", "old", "c0", "r0", "u1", "t1", "c1"]
    );
    list.push(call("c2"));
    assert_eq!(
        fold_with(&list, 3, &[]),
        ["u0", "fold(old)", "c0", "r0", "u1", "t1", "c1", "c2"]
    );
}

#[test]
fn calls_already_taken_in_stay_folded_when_the_recent_window_shrinks_for_a_moment() {
    // c4's draft is gone and its record has not arrived yet: c1 keeps its fold.
    let list = [user("u1"), call("c1"), call("c2"), call("c3")];
    assert_eq!(fold_with(&list, 3, &["c1"]), ["u1", "fold(c1)", "c2", "c3"]);
}

#[test]
fn calls_in_flight_drafts_and_live_reasoning_never_fold() {
    let list = [
        user("u1"),
        call("c1"),
        unfoldable_call("waiting"),
        call("c2"),
        live_thought("t1"),
        reply("a1"),
        user("u2"),
    ];
    assert_eq!(
        fold_with(&list, 0, &[]),
        ["u1", "fold(c1)", "waiting", "fold(c2)", "t1", "a1", "u2"]
    );
}

#[test]
fn the_live_part_takes_members_in_one_at_a_time_oldest_first_once_admitted() {
    let mut folder = LiveFolder::default();
    let start = [user("u1"), call("c1")];
    assert_eq!(live(&mut folder, &start, true, 0).0, ["u1", "c1"]);

    // A watched view gets new rows a frame at a time.
    let later = [
        user("u1"),
        call("c1"),
        thought("t2"),
        call("c2"),
        call("c3"),
        call("c4"),
    ];
    for shown in start.len() + 1..later.len() {
        live(&mut folder, &later[..shown], true, 0);
    }
    let (shape, turn) = live(&mut folder, &later, true, 0);
    assert_eq!(turn.next, Some(key("c1")));
    assert_eq!(shape, ["u1", "c1", "t2", "c2", "c3", "c4"]);

    folder.admit(key("c1"), 0);
    let (shape, turn) = live(&mut folder, &later, true, 0);
    assert_eq!(shape, ["u1", "fold(c1)", "t2", "c2", "c3", "c4"]);
    folder.admit(turn.next.unwrap(), 0);
    let (shape, turn) = live(&mut folder, &later, true, 0);
    assert_eq!(shape, ["u1", "fold(c1,t2)", "c2", "c3", "c4"]);
    assert_eq!(turn.next, None);
}

#[test]
fn a_conversation_first_seen_mid_run_folds_at_once() {
    let mut folder = LiveFolder::default();
    let list = [user("u1"), call("c1"), call("c2"), call("c3"), call("c4")];
    let (shape, turn) = live(&mut folder, &list, true, 0);
    assert_eq!(shape, ["u1", "fold(c1)", "c2", "c3", "c4"]);
    assert_eq!(turn.next, None);
}

/// Shows `count` calls one at a time, `gap` ms apart.
fn arrive(count: usize, gap: i64) -> (LiveFolder, Vec<N>, i64) {
    let mut folder = LiveFolder::default();
    let mut list = vec![user("u1")];
    folder.fold(&nodes(&list), true, 0);
    for ix in 1..=count {
        list.push(call(&format!("c{ix}")));
        folder.fold(&nodes(&list), true, ix as i64 * gap);
    }
    (folder, list, count as i64 * gap)
}

#[test]
fn a_card_stays_readable_before_it_folds_and_slow_calls_fold_at_their_own_pace() {
    let pacing = &ABSORB_PACING;
    // Calls 0.3 s apart: c1 is due at once but showed only 1.2 s ago.
    let (mut fast, list, now) = arrive(4, 300);
    let turn = fast.fold(&nodes(&list), true, now);
    assert_eq!(turn.next, Some(key("c1")));
    assert_eq!(turn.next_at, 300 + pacing.min_dwell_ms);

    // Calls 5 s apart: each card has long been readable, folds right away,
    // and the next one waits the (capped) arrival gap.
    let (mut slow, list, now) = arrive(5, 5000);
    let turn = slow.fold(&nodes(&list), true, now);
    assert_eq!(turn.next, Some(key("c1")));
    assert!(turn.next_at <= now);
    slow.admit(key("c1"), now);
    let after = slow.fold(&nodes(&list), true, now);
    assert_eq!(after.next_at, now + pacing.max_gap_ms);
}

#[test]
fn a_burst_bigger_than_the_window_drains_quickly_while_the_run_goes_on() {
    let (mut folder, list, now) = arrive(8, 100);
    folder.admit(key("c1"), now);
    let turn = folder.fold(&nodes(&list), true, now);
    assert_eq!(turn.next, Some(key("c2")));
    assert_eq!(turn.next_at, now + ABSORB_PACING.burst_gap_ms);
}

#[test]
fn a_finished_run_drains_its_recent_calls_steadily_after_a_moment() {
    let pacing = &ABSORB_PACING;
    let mut folder = LiveFolder::default();
    let list = [user("u1"), call("c1"), call("c2"), reply("r1")];
    folder.fold(&nodes(&list[..1]), true, 0);
    assert_eq!(folder.fold(&nodes(&list), true, 0).next, None);
    let idle = folder.fold(&nodes(&list), false, 10_000);
    assert_eq!(idle.next, Some(key("c1")));
    assert_eq!(idle.next_at, 10_000 + pacing.end_linger_ms);
    folder.admit(key("c1"), 11_500);
    assert_eq!(
        folder.fold(&nodes(&list), false, 11_500).next_at,
        11_500 + pacing.min_gap_ms
    );
    folder.admit(key("c2"), 12_200);
    assert_eq!(
        live(&mut folder, &list, false, 20_000).0,
        ["u1", "fold(c1,c2)", "r1"]
    );
}

#[test]
fn an_update_that_catches_up_folds_what_the_reader_never_saw_at_once() {
    // The view showed c1 and c2, then was hidden while c3..c8 arrived and
    // the run ended; it gets all of it in one update when shown again.
    let mut folder = LiveFolder::default();
    let shown = [user("u1"), call("c1"), call("c2")];
    folder.fold(&nodes(&shown[..1]), true, 0);
    folder.fold(&nodes(&shown), true, 1000);
    let mut missed = shown.to_vec();
    missed.extend((3..=8).map(|ix| call(&format!("c{ix}"))));
    missed.push(reply("r1"));
    let (shape, back) = live(&mut folder, &missed, false, 60_000);
    assert_eq!(shape, ["u1", "fold(c1,c2,c3,c4,c5,c6,c7,c8)", "r1"]);
    assert_eq!(back.next, None);
}

#[test]
fn a_finished_run_drains_a_backlog_bigger_than_the_window_quickly() {
    let (mut folder, list, now) = arrive(8, 100);
    folder.admit(key("c1"), now);
    let turn = folder.fold(&nodes(&list), false, now);
    assert_eq!(turn.next, Some(key("c2")));
    assert_eq!(turn.next_at, now + ABSORB_PACING.burst_gap_ms);
}

// ---- FoldedRows: the shown rows and their changes ------------------------

use crate::transcript::rows::{LiveOutput, ToolKey, ToolRow, ToolStatus};
use serde_json::{Map, Value};

fn tool_row(id: &str, status: ToolStatus, version: u64) -> Rc<Row> {
    let key = ToolKey::Provider(id.to_string());
    Rc::new(Row {
        key: RowKey::Tool(key.clone()),
        version,
        kind: RowKind::Tool(Box::new(ToolRow {
            outcome_unknown: false,
            key,
            record_id: None,
            name: "read".into(),
            arguments: Map::new(),
            partial_args: None,
            status,
            args_preview: Value::Null,
            result_preview: Value::Null,
            overflow: None,
            live_output: LiveOutput::default(),
            interaction: None,
            supervising: false,
            supervision: None,
            started_at: None,
            finished_at: None,
        })),
    })
}

fn user_row(id: &str) -> Rc<Row> {
    Rc::new(Row {
        key: key(id),
        version: 1,
        kind: RowKind::User {
            text: "Go".into(),
            queued: None,
            event_id: None,
        },
    })
}

fn shown(folded: &FoldedRows, base: &[Rc<Row>]) -> Vec<String> {
    (0..folded.len())
        .map(|ix| folded.row(ix, base).unwrap().key.id_string())
        .collect()
}

#[test]
fn shown_rows_follow_the_transcript_and_report_minimal_changes() {
    let mut folded = FoldedRows::default();
    let mut base = vec![
        user_row("u1"),
        tool_row("a", ToolStatus::Completed, 1),
        tool_row("b", ToolStatus::Completed, 1),
        user_row("u2"),
    ];
    // First seen while idle: everything settled folds at once.
    folded.refold(&base, false, 0);
    assert_eq!(
        shown(&folded, &base),
        ["event:u1:0", "fold:tool:p:a", "event:u2:0"]
    );
    assert_eq!(folded.index_of(&base[2].key), Some(1));

    // A running call appended after the last row: one splice at the end.
    base.push(tool_row("c", ToolStatus::Running, 1));
    let changes = folded.apply(
        &base,
        &[RowChange::Splice {
            range: 4..4,
            count: 1,
        }],
        false,
        10,
    );
    assert_eq!(
        changes,
        [RowChange::Splice {
            range: 3..3,
            count: 1
        }]
    );

    // Output on the running call updates its row in place.
    base[4] = tool_row("c", ToolStatus::Running, 2);
    let changes = folded.apply(&base, &[RowChange::Updated(4)], false, 20);
    assert_eq!(changes, [RowChange::Updated(3)]);
}

#[test]
fn a_settling_call_is_taken_in_at_its_pace_and_animates_once() {
    let mut folded = FoldedRows::default();
    let mut base = vec![user_row("u1")];
    folded.refold(&base, true, 0);
    for (ix, id) in ["a", "b", "c", "d"].iter().enumerate() {
        base.push(tool_row(id, ToolStatus::Completed, 1));
        folded.apply(
            &base,
            &[RowChange::Splice {
                range: ix + 1..ix + 1,
                count: 1,
            }],
            true,
            (ix as i64 + 1) * 100,
        );
    }
    // "a" is outside the recent window, due after its dwell time.
    let (next, at) = folded.next_absorb().cloned().unwrap();
    assert_eq!(next, base[1].key);
    assert_eq!(at, 100 + ABSORB_PACING.min_dwell_ms);
    assert_eq!(folded.len(), 5);

    let changes = folded.admit(next.clone(), &base, true, at);
    // The call's row becomes the fold row in place.
    assert_eq!(
        changes,
        [RowChange::Splice {
            range: 1..2,
            count: 1
        }]
    );
    assert_eq!(shown(&folded, &base)[1], fold_key(&base[1].key).id_string());
    assert_eq!(folded.absorbing(at + 100), Some(&next));
    assert_eq!(folded.absorbing(at + ABSORB_MOTION_MS), None);
}
