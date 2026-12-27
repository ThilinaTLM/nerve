use super::*;

#[test]
fn a_lead_is_busy_while_its_sub_agent_works() {
    let state = |own: &str, child: &str| {
        State::of(&json!({ "conversation": { "status": own }, "queue": [],
            "children": [{ "status": child }] }))
    };
    assert_eq!(state("idle", "running"), State::Busy);
    assert_eq!(state("idle", "waiting"), State::Waiting);
    assert_eq!(state("failed", "idle"), State::Ended("failed".into()));
}

#[test]
fn queued_input_is_still_to_come() {
    let snapshot = json!({ "conversation": { "status": "idle" }, "queue": [{}], "children": [] });
    assert_eq!(State::of(&snapshot), State::Busy);
}
