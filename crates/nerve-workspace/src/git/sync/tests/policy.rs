use super::*;

fn demand(visible: bool, detail: &[&str], hint: Option<&str>) -> Demand {
    Demand {
        visible,
        detail: detail.iter().map(|repo| (*repo).to_owned()).collect(),
        hint: hint.map(str::to_owned),
    }
}

fn dirty(at: u64, immediate: bool) -> Dirty {
    Dirty::mark(None, at, immediate)
}

#[test]
fn priorities_are_mutation_detail_selected_visible_hint() {
    let all = ProjectDemand::of([demand(true, &["d"], Some("h"))].iter());
    let of = |repo: &str, mutation, warm| all.priority(repo, Some("s"), mutation, warm);
    assert_eq!(of("d", true, false), Some(Priority::Mutation));
    assert_eq!(of("d", false, false), Some(Priority::Detail));
    assert_eq!(of("s", false, false), Some(Priority::Selected));
    assert_eq!(of("v", false, false), Some(Priority::Visible));
    assert_eq!(of("h", false, true), Some(Priority::Hint));
    assert_eq!(of("h", false, false), Some(Priority::Visible));
    let hidden = ProjectDemand::of([demand(false, &[], Some("h"))].iter());
    assert_eq!(
        hidden.priority("h", None, false, false),
        Some(Priority::Hint)
    );
    assert!(hidden.wants_detail("h"));
    assert_eq!(hidden.priority("v", None, true, false), None);
    let merged =
        ProjectDemand::of([demand(false, &["a"], None), demand(true, &["b", "a"], None)].iter());
    assert!(merged.visible);
    assert_eq!(merged.details, ["a", "b"]);
}

#[test]
fn the_limit_leaves_lower_priorities_queued() {
    let candidates = vec![
        ("visible", Priority::Visible, dirty(0, true)),
        ("detail", Priority::Detail, dirty(5, true)),
        ("mutation", Priority::Mutation, dirty(9, true)),
    ];
    assert_eq!(
        plan(candidates.clone(), 10, 0, 2),
        (vec!["mutation", "detail"], None)
    );
    assert_eq!(plan(candidates, 10, 2, 2), (vec![], None));
}

#[test]
fn the_debounce_trails_the_last_change_up_to_a_maximum() {
    let first = dirty(1_000, false);
    assert_eq!(first.due_at(), 1_000 + DEBOUNCE_MS);
    assert_eq!(Dirty::mark(Some(first), 1_200, false).due_at(), 1_500);
    assert_eq!(
        Dirty::mark(Some(first), 2_900, false).due_at(),
        1_000 + MAX_WAIT_MS
    );
    let immediate = Dirty::mark(Some(dirty(1_000, true)), 1_100, false);
    assert!(immediate.immediate);
    assert_eq!(immediate.due_at(), 1_000);
    let waiting = vec![
        ("later", Priority::Visible, dirty(200, false)),
        ("sooner", Priority::Visible, dirty(100, false)),
    ];
    assert_eq!(plan(waiting, 150, 0, 2), (vec![], Some(400)));
}

#[test]
fn uncertain_scopes_are_polled_no_earlier_than_the_interval() {
    assert_eq!(next_uncertain_poll(None, 5), 5 + UNCERTAIN_POLL_MS);
    assert_eq!(next_uncertain_poll(Some(0), 5), UNCERTAIN_POLL_MS);
    assert_eq!(
        next_uncertain_poll(Some(0), UNCERTAIN_POLL_MS * 2),
        UNCERTAIN_POLL_MS * 2
    );
}
