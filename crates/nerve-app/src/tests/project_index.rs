use gpui::TestAppContext;
use serde_json::json;

use super::*;

fn summary(id: &str, status: &str, updated: &str) -> ConversationSummary {
    serde_json::from_value(json!({
        "id": id, "projectId": "proj_1", "title": id, "status": status,
        "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": updated,
        "childCount": 0, "paused": false, "pendingWork": false, "references": [],
        "pendingInput": null, "completedAt": null, "pinnedAt": null,
        "statusClearedAt": null, "lastUserMessageAt": null, "lastParentPromptAt": null,
        "parentConversationId": null, "parentToolCallId": null,
    }))
    .expect("summary")
}

#[gpui::test]
fn a_result_is_unseen_until_opened_unless_the_user_watched_it(cx: &mut TestAppContext) {
    let list = cx.new(|_| ConversationList::default());
    for (id, viewing) in [("away", false), ("watched", true)] {
        list.update(cx, |list, cx| {
            list.upsert(
                summary(id, "running", "2026-01-01T00:00:00.000Z"),
                viewing,
                cx,
            );
            list.upsert(
                summary(id, "failed", "2026-01-02T00:00:00.000Z"),
                viewing,
                cx,
            );
        });
    }
    let unseen = |cx: &TestAppContext| list.read_with(cx, |l, _| l.unseen().clone());
    assert_eq!(unseen(cx), HashSet::from(["away".to_string()]));
    list.update(cx, |list, cx| list.mark_seen("away", cx));
    assert!(unseen(cx).is_empty());
}
