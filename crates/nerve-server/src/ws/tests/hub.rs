use serde_json::json;

use super::*;
use crate::access::clock;

fn changed(status: &str) -> Change {
    let summary = serde_json::from_value(json!({
        "id": "conv_1", "projectId": "proj_1", "parentConversationId": null,
        "parentToolCallId": null, "title": "t", "status": status,
        "statusClearedAt": null, "paused": false, "pinnedAt": null, "completedAt": null,
        "lastUserMessageAt": null, "createdAt": "2026-01-01T00:00:00.000Z",
        "updatedAt": "2026-01-01T00:00:00.000Z", "references": [], "childCount": 0,
        "pendingWork": false, "pendingInput": null,
    }));
    Change::ConversationChanged {
        summary: Box::new(summary.unwrap()),
    }
}

#[tokio::test]
async fn a_change_from_the_database_thread_can_start_a_push() {
    let home = tempfile::tempdir().unwrap();
    let access = AccessService::open(home.path(), "token".into(), None, clock::system())
        .await
        .unwrap();
    let hub = Arc::new(Hub::default());
    hub.attach_push(access.clone(), Vec::new());

    let changes = Changes(hub);
    // Engine changes are sent from a thread without a runtime.
    std::thread::spawn(move || {
        changes.send(changed("running"));
        changes.send(changed("idle"));
    })
    .join()
    .unwrap();
    access.push.settled().await;
}
