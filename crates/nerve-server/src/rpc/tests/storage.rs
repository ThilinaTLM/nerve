use super::*;

fn candidate(id: &str, updated_at: &str, held: bool) -> Candidate {
    Candidate {
        id: id.to_owned(),
        updated_at: updated_at.to_owned(),
        completed: false,
        held,
    }
}

#[test]
fn a_prune_keeps_the_newest_and_counts_the_held_ones_it_would_have_removed() {
    let candidates = vec![
        candidate("new", "2026-03-03T00:00:00.000Z", false),
        candidate("pinned", "2026-02-02T00:00:00.000Z", true),
        candidate("old", "2026-01-01T00:00:00.000Z", false),
    ];
    let request = serde_json::from_value(json!({ "strategy": "keepLatest", "keepLatest": 1 }));

    let (remove, skipped) = prunable(candidates, &request.unwrap(), 0);

    assert_eq!((remove, skipped), (vec!["old".to_owned()], 1));
}
