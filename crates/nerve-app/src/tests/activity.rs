use super::*;

fn summary(status: &str, extra: serde_json::Value) -> ConversationSummary {
    let mut base = serde_json::json!({
        "id": "conv_1", "projectId": "proj_1", "title": "T", "status": status,
        "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:00.000Z",
        "childCount": 0, "paused": false, "pendingWork": false, "references": [],
        "pendingInput": null, "completedAt": null, "pinnedAt": null,
        "statusClearedAt": null, "lastUserMessageAt": null, "lastParentPromptAt": null,
        "parentConversationId": null, "parentToolCallId": null,

    });
    base.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    serde_json::from_value(base).expect("summary")
}

#[test]
fn most_urgent_prefers_the_user_then_failures_then_running() {
    let running = summary("running", serde_json::json!({}));
    let failed = summary("failed", serde_json::json!({}));
    let done = summary(
        "idle",
        serde_json::json!({"completedAt": "2026-01-01T00:00:00.000Z"}),
    );
    assert_eq!(most_urgent([&done]), Indicator::Idle);
    assert_eq!(most_urgent([&done, &running]), Indicator::Running);
    assert_eq!(most_urgent([&running, &failed]), Indicator::Error);
    let waiting = summary("waiting", serde_json::json!({}));
    assert_eq!(most_urgent([&failed, &waiting]), Indicator::NeedsUser);
}

#[test]
fn results_are_finished_failed_or_interrupted_runs() {
    let running = summary("running", serde_json::json!({}));
    let idle = summary("idle", serde_json::json!({}));
    let still_working = summary("idle", serde_json::json!({"pendingWork": true}));
    assert!(ends_with_result(&running, &idle));
    assert!(!ends_with_result(&running, &still_working));
    assert!(!ends_with_result(&idle, &idle));
    assert!(ends_with_result(
        &idle,
        &summary("failed", serde_json::json!({}))
    ));
    assert!(ends_with_result(
        &running,
        &summary("interrupted", serde_json::json!({}))
    ));
    assert_eq!(
        Indicator::of(&idle).with_unseen(true),
        Indicator::ResultReady
    );
    assert_eq!(Indicator::Error.with_unseen(true), Indicator::Error);
}
