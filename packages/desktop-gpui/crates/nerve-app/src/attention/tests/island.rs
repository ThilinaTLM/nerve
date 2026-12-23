use super::*;

fn keys(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|k| k.to_string()).collect()
}

fn items(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(k, c)| (k.to_string(), c.to_string()))
        .collect()
}

fn set(keys: &[&str]) -> HashSet<String> {
    keys.iter().map(|k| k.to_string()).collect()
}

fn trust(key: &str) -> Arrival {
    Arrival::Trust(key.into())
}

fn conversation(key: &str) -> Arrival {
    Arrival::Conversation(key.into())
}

fn baselined() -> IslandState {
    let mut state = IslandState::default();
    state.observe_trust("p", &[]);
    state.observe_conversations(&[], None);
    state
}

#[test]
fn what_waits_at_the_first_read_is_quiet_per_scope() {
    let mut state = IslandState::default();
    state.observe_trust("p", &keys(&["t1"]));
    state.observe_conversations(&items(&[("c1", "x")]), None);
    assert_eq!(state.phase, Phase::Compact);
    // Switching projects is quiet too; a new key in a known scope arrives.
    state.observe_trust("q", &keys(&["t2"]));
    assert_eq!(state.phase, Phase::Compact);
    state.observe_trust("q", &keys(&["t2", "t3"]));
    assert_eq!(state.arrival, Some(trust("t3")));
}

#[test]
fn arrivals_queue_trust_first_and_never_stack() {
    let mut state = baselined();
    state.observe_conversations(&items(&[("c1", "x")]), None);
    assert_eq!(state.arrival, Some(conversation("c1")));
    state.observe_conversations(&items(&[("c1", "x"), ("c2", "y")]), None);
    state.observe_trust("p", &keys(&["t1"]));
    // The conversation already showing stays; the trust item goes next.
    assert_eq!(state.arrival, Some(conversation("c1")));
    assert_eq!(state.queue, [trust("t1"), conversation("c2")]);
    state.settle();
    assert_eq!(state.arrival, Some(trust("t1")));
    state.settle();
    state.settle();
    assert_eq!(state.phase, Phase::Compact);
    assert_eq!(state.arrival, None);
}

#[test]
fn the_open_conversation_never_arrives_and_nothing_arrives_twice() {
    let mut state = baselined();
    state.observe_conversations(&items(&[("c1", "open")]), Some("open"));
    assert_eq!(state.phase, Phase::Compact);
    state.observe_conversations(&items(&[("c1", "open")]), None);
    assert_eq!(state.phase, Phase::Compact);
}

#[test]
fn later_hides_island_and_marker_until_a_new_trust_item() {
    let mut state = baselined();
    state.observe_trust("p", &keys(&["t1"]));
    state.later();
    assert!(!state.shown(1, 1, 0));
    assert!(!state.marker_shown(1));
    state.observe_conversations(&items(&[("c1", "x")]), None);
    assert_eq!(state.phase, Phase::Later);
    let before = state.trust_arrivals;
    state.observe_trust("p", &keys(&["t1", "t2"]));
    assert_eq!(state.arrival, Some(trust("t2")));
    assert_eq!(state.trust_arrivals, before + 1);
    assert!(state.marker_shown(2));
}

#[test]
fn the_marker_shows_trust_items_only() {
    assert!(!baselined().marker_shown(0));
    assert!(baselined().shown(0, 1, 0));
    assert!(!baselined().shown(0, 0, 0));
}

#[test]
fn a_decided_item_leaves_the_line_and_expanding_drops_arrivals() {
    let mut state = baselined();
    state.observe_trust("p", &keys(&["t1", "t2"]));
    state.prune(&set(&["t2"]), &set(&[]), &set(&[]));
    assert_eq!(state.arrival, Some(trust("t2")));
    state.expand();
    assert_eq!(state.arrival, None);
    assert!(state.queue.is_empty());
    state.observe_trust("p", &keys(&["t2", "t3"]));
    assert_eq!(state.phase, Phase::Expanded);
    state.collapse();
    assert_eq!(state.phase, Phase::Compact);
}

#[test]
fn work_replaces_work_but_never_what_waits() {
    let mut state = baselined();
    state.arrive_work("w1", false);
    state.arrive_work("w2", false);
    assert_eq!(
        state.arrival,
        Some(Arrival::Work {
            key: "w2".into(),
            finished: false
        })
    );
    state.observe_conversations(&items(&[("c", "c")]), None);
    assert_eq!(state.arrival, Some(conversation("c")));
    state.arrive_work("w2", true);
    assert_eq!(state.arrival, Some(conversation("c")));
    assert_eq!(state.recent_work, ["w2"]);
    state.settle();
    assert_eq!(state.phase, Phase::Compact);
}

#[test]
fn the_open_list_and_later_take_no_work_lines() {
    let mut state = baselined();
    state.expand();
    state.arrive_work("w", true);
    assert_eq!(state.phase, Phase::Expanded);
    assert!(state.shown(0, 0, 0));
    state.collapse();
    assert!(state.recent_work.is_empty());
    assert!(!state.shown(0, 0, 0));
    assert!(state.shown(0, 0, 1));
    state.later();
    state.arrive_work("x", false);
    assert_eq!(state.phase, Phase::Later);
}

#[test]
fn work_that_is_gone_leaves_the_line_and_the_finished_list() {
    let mut state = baselined();
    state.arrive_work("w", true);
    state.prune(&set(&[]), &set(&[]), &set(&[]));
    assert_eq!(state.phase, Phase::Compact);
    assert!(state.recent_work.is_empty());
}

#[test]
fn work_counts_and_labels() {
    assert_eq!(work_count(Some((3., 12.))), "3/12");
    assert_eq!(work_count(Some((1., 1.))), "");
    assert_eq!(work_compact_label(&[Some((3., 12.))]), "3/12");
    assert_eq!(
        work_compact_label(&[Some((1., 4.)), Some((1., 4.))]),
        "2 · 25%"
    );
    assert_eq!(work_compact_label(&[None, None]), "2");
    assert_eq!(waiting_label(3), "3 waiting for your review");
}
