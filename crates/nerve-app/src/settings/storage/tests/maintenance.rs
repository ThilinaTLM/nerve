use serde_json::json;

use super::*;

fn operation(id: &str, revision: u64, status: &str) -> MaintenanceOperation {
    let done = !matches!(status, "queued" | "running" | "cancelling");
    let mut value = json!({
        "id": id, "revision": revision, "kind": "storage_cleanup",
        "request": { "kind": "storage_cleanup", "parameters": { "clearCache": true } },
        "status": status,
        "createdAt": format!("2026-09-0{}T00:00:00.000Z", if id == "old" { 1 } else { 2 }),
        "updatedAt": "2026-09-02T00:00:00.000Z",
        "phase": "cache", "message": "Clearing cache",
        "cancellable": true, "cancellationRequested": false,
        "completedItems": 0, "completedTargets": 1, "totalTargets": 4,
        "removedConversationCount": 0, "removedLaunchCount": 0,
        "skippedActiveAgentCount": 0, "skippedActiveLaunchCount": 0,
        "freedBytes": 2048, "warnings": [],
    });
    if done {
        value["completedAt"] = json!("2026-09-02T00:01:00.000Z");
    }
    serde_json::from_value(value).unwrap()
}

#[test]
fn late_updates_are_ignored() {
    let mut state = Maintenance::default();
    state.apply(Some(operation("new", 3, "running")));
    state.apply(Some(operation("new", 2, "succeeded")));
    state.apply(Some(operation("old", 9, "running")));
    state.apply(None);
    let current = state.operation().unwrap();
    assert_eq!((current.id.as_str(), current.revision), ("new", 3));
}

#[test]
fn only_a_cleanup_seen_here_reports_its_end() {
    let mut state = Maintenance::default();
    // Finished before the page opened: not shown, and no rescan.
    assert!(!state.apply(Some(operation("old", 2, "succeeded"))));
    assert!(state.shown().is_none());

    state.apply(Some(operation("new", 1, "running")));
    assert!(state.active() && state.shown().is_some());
    assert!(state.apply(Some(operation("new", 2, "succeeded"))));
    assert!(!state.apply(Some(operation("new", 3, "succeeded"))));
    assert!(state.shown().is_some());
    state.dismiss();
    assert!(state.shown().is_none());
}

#[test]
fn the_message_says_what_happened() {
    let running = operation("new", 1, "running");
    assert_eq!(summary(&running).title, "Cleaning up · 1 of 4 items");
    assert_eq!(progress(&running), Some(0.25));
    let mut failed = operation("new", 2, "succeeded");
    failed.result = serde_json::from_value(json!({
        "kind": "storage_cleanup",
        "targets": [
            { "target": "cache", "outcome": "succeeded", "freedBytes": 1, "removedItems": 1, "skipped": 0 },
            { "target": "tmp", "outcome": "failed", "freedBytes": 0, "removedItems": 0, "skipped": 0, "error": "busy" },
        ],
    }))
    .unwrap();
    let summary = summary(&failed);
    assert_eq!(summary.title, "Cleanup finished · freed 2.0 KB");
    assert_eq!(summary.tone, Tone::Warning);
    assert_eq!(summary.text.as_deref(), Some("Cleaned Cache."));
    assert_eq!(summary.problems, ["Temporary files: busy"]);
    assert_eq!(progress(&failed), None);
}
