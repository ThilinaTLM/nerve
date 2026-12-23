use serde_json::{Value, json};

use super::*;

fn ready() -> Result<Value, String> {
    Ok(json!({
        "status": "ready",
        "preview": {
            "target": { "document": "profile" }, "sourceDigest": "a", "candidateDigest": "b",
            "candidateVersion": 1, "candidate": {}, "changedPaths": ["/label"],
        },
    }))
}

#[test]
fn only_a_preview_on_screen_can_be_applied() {
    let mut repair = Repair::default();
    let generation = repair.start_preview().unwrap();
    repair.previewed(generation, ready());
    let request = repair.start_apply().unwrap();
    assert_eq!(request.get("changedPaths"), None);
    repair.applied(Ok(json!({ "status": "saved" })));
    assert_eq!(repair.start_apply(), None);

    repair.dismiss();
    assert_eq!(repair.start_apply(), None);
}

#[test]
fn a_dismissed_preview_cannot_authorise_an_apply() {
    let mut repair = Repair::default();
    let generation = repair.start_preview().unwrap();
    repair.dismiss();
    repair.previewed(generation, ready());
    assert_eq!(repair.start_apply(), None);
}

#[test]
fn a_failed_apply_keeps_the_confirmation_and_a_refused_one_drops_it() {
    let mut repair = Repair::default();
    let generation = repair.start_preview().unwrap();
    repair.previewed(generation, ready());
    let first = repair.start_apply().unwrap();
    assert!(!repair.applied(Err("lost".into())));
    assert_eq!(repair.start_apply(), Some(first));
    assert!(!repair.applied(Ok(json!({ "status": "conflict" }))));
    assert_eq!(repair.start_apply(), None);
}
