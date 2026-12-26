use serde_json::json;

use super::*;

#[test]
fn a_planted_difference_is_located_and_approvals_must_be_used() {
    let mut found = Vec::new();
    compare(
        "replies",
        &json!([{ "title": "a", "n": 1 }]),
        &json!([{ "title": "b", "n": 1, "extra": true }]),
        &mut found,
    );
    let at: Vec<&str> = found.iter().map(|d| d.at.as_str()).collect();
    assert_eq!(at, ["replies/0/extra", "replies/0/title"]);

    let approval = |at: &str| Approval {
        at: at.into(),
        kind: "changed".into(),
        reason: "r".into(),
        reference: "r".into(),
        approved_by: None,
    };
    let approvals = [approval("replies/*/title"), approval("replies/*/gone")];
    let stale = approve(&mut found, &approvals);
    assert_eq!(found.len(), 1);
    assert_eq!(stale[0].at, "replies/*/gone");
}

#[test]
fn an_excerpt_starts_near_the_first_differing_byte() {
    let left = format!("{}A", "x".repeat(500));
    let right = format!("{}B", "x".repeat(500));
    let (first, a, b) = excerpt(&left, &right);
    assert_eq!(first, 500);
    assert!(a.ends_with('A') && b.ends_with('B') && a.len() < 200);
}

#[test]
fn a_replaced_queue_notice_is_no_difference() {
    let queues = |states: &[u8]| {
        let notices: Vec<_> = states
            .iter()
            .map(|state| json!({ "event": { "data": { "conversationId": "c", "queue": state } } }))
            .collect();
        json!({ "notice:conversations:conversation.queue": notices })
    };
    let differs = |reference: &[u8], candidate: &[u8]| {
        let (mut left, mut right) = (queues(reference), queues(candidate));
        settle_replaced(&mut left, &mut right);
        left != right
    };
    assert!(!differs(&[1, 0, 2, 0], &[0, 2, 0]));
    assert!(!differs(&[1, 0], &[1, 2, 0]));
    // The last one is missing, or a notice the other side never had.
    assert!(differs(&[1, 0], &[1]));
    assert!(differs(&[1, 0, 2], &[3, 2]));
    assert!(differs(&[1, 0], &[0, 1]));
}

#[test]
fn a_replaced_tool_call_notice_counts_per_call() {
    let calls = |states: &[(&str, u8)]| {
        let notices: Vec<_> = states
            .iter()
            .map(|(id, state)| json!({ "event": { "data": { "toolCall": { "id": id, "state": state } } } }))
            .collect();
        json!({ "notice:conversations:conversation.toolCall": notices })
    };
    let differs = |reference: &[(&str, u8)], candidate: &[(&str, u8)]| {
        let (mut left, mut right) = (calls(reference), calls(candidate));
        settle_replaced(&mut left, &mut right);
        left != right
    };
    assert!(!differs(
        &[("a", 1), ("a", 2), ("b", 1)],
        &[("a", 2), ("b", 1)]
    ));
    assert!(differs(
        &[("a", 1), ("a", 2), ("b", 1)],
        &[("a", 1), ("b", 1)]
    ));
    assert!(differs(&[("a", 1), ("b", 1)], &[("a", 1)]));
}
