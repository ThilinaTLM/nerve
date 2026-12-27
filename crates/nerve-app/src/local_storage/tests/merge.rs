use super::*;
use serde_json::json;

#[test]
fn each_tab_keeps_its_own_drafts() {
    let base = json!({ "a": "old", "b": "old", "sent": "x" });
    // This tab edited `a`, added `mine` and sent `sent`.
    let ours = json!({ "a": "ours", "b": "old", "mine": "new" });
    // Meanwhile another edited `b` and added `other`.
    let theirs = json!({ "a": "old", "b": "theirs", "sent": "x", "other": "new" });
    assert_eq!(
        merge(Some(&base), &ours, &theirs),
        json!({ "a": "ours", "b": "theirs", "mine": "new", "other": "new" })
    );
}

#[test]
fn a_draft_sent_in_another_tab_stays_gone() {
    let base = json!({ "a": "text", "b": "text" });
    let theirs = json!({ "b": "text" });
    assert_eq!(merge(Some(&base), &base, &theirs), theirs);
    // Unless this tab went on writing it.
    let ours = json!({ "a": "more text", "b": "text" });
    assert_eq!(merge(Some(&base), &ours, &theirs), ours);
}

#[test]
fn plain_values_follow_whoever_changed_them() {
    let (old, new) = (json!("graphite"), json!("paper"));
    assert_eq!(merge(Some(&old), &old, &new), new);
    assert_eq!(merge(Some(&old), &new, &old), new);
}

#[test]
fn reports_the_entries_another_tab_changed() {
    let before = json!({ "a": 1, "b": 1, "c": 1 });
    let after = json!({ "a": 1, "b": 2, "d": 1 });
    let changed: Vec<_> = changed_entries(Some(&before), &after).into_iter().collect();
    assert_eq!(changed, ["b", "c", "d"]);
}
