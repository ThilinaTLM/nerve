use serde_json::json;

use super::*;

fn issue(classification: &str, reset_offered: bool) -> ConfigIssue {
    serde_json::from_value(json!({
        "projectId": "proj_1", "type": "launch-definitions", "label": "Launch Definitions",
        "resetDescription": "Saved launches are removed.", "path": "/p/.nerve/launches.json",
        "classification": classification, "message": "Bad JSON", "resetOffered": reset_offered,
    }))
    .unwrap()
}

#[test]
fn actions_follow_the_classification() {
    use IssueAction as A;
    assert_eq!(issue_actions(&issue("migrated", true)), [A::Dismiss]);
    assert_eq!(
        issue_actions(&issue("legacy", false)),
        [A::OpenFolder, A::Reload, A::RemoveOld]
    );
    assert_eq!(
        issue_actions(&issue("corrupted", true)),
        [A::OpenFile, A::Reload, A::Reset]
    );
    for (class, offered) in [("corrupted", false), ("incompatible", true)] {
        assert_eq!(
            issue_actions(&issue(class, offered)),
            [A::OpenFile, A::Reload]
        );
    }
}

#[test]
fn old_files_are_removed_rather_than_reset() {
    let legacy = issue("legacy", false);
    assert_eq!(
        legacy.resolve_params(true),
        json!({"projectId": "proj_1", "type": "legacy-files", "action": "remove-legacy", "confirmed": true})
    );
    assert_eq!(
        legacy.resolve_params(false),
        json!({"projectId": "proj_1", "type": "launch-definitions", "action": "reload"})
    );
    assert_eq!(issue_reset_copy(&legacy).2, "Remove old files");
    let corrupted = issue("corrupted", true);
    assert_eq!(corrupted.resolve_params(true)["action"], "reset");
    assert_eq!(
        issue_reset_copy(&corrupted),
        (
            "Reset launch definitions?".into(),
            "Saved launches are removed. The original file is kept in quarantine.".into(),
            "Reset"
        )
    );
}

#[test]
fn a_failed_request_keeps_the_notice_and_offers_retry() {
    let mut notice = SettingsNotice::default();
    assert!(notice.begin());
    assert!(!notice.begin(), "one request at a time");
    notice.finish(Ok(serde_json::from_value(json!({
        "invalid": [{"id": "ui", "path": "/h/ui.json", "reason": "Bad JSON"}]
    }))
    .unwrap()));
    notice.begin();
    notice.finish(Err("offline".into()));
    assert_eq!(
        (notice.invalid(), notice.error.as_deref()),
        (1, Some("offline"))
    );
    notice.begin();
    notice.finish(Ok(serde_json::from_value(json!({"invalid": []})).unwrap()));
    assert!(!notice.shown());
}
