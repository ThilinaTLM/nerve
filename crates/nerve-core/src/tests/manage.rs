//! Head selection, fork and delete.

use super::fakes::{Harness, text};
use crate::PreviewTarget;
use nerve_contracts::ConversationStatus;

async fn answered(harness: &Harness) -> String {
    let id = harness.conversation().await;
    harness.respond(text("answer"));
    harness.prompt(&id, "input", "question").await;
    harness
        .until(&id, |s| {
            s.last_sequence >= 4 && s.conversation.status == ConversationStatus::Idle
        })
        .await;
    id
}

#[tokio::test]
async fn a_fork_copies_the_path_and_adds_a_notice() {
    let harness = Harness::new().await;
    let id = answered(&harness).await;
    let tree = harness.engine.tree(&id).await.unwrap();
    // The third event is the response: the path ends inside the execution.
    let fork = harness.engine.fork(&id, &tree[2].id).await.unwrap();
    assert!(fork.conversation.title.starts_with("F1: "));
    assert_eq!(
        harness.history(&fork.conversation.id).await,
        [
            "started",
            "user_message",
            "assistant_message",
            "completed",
            "system_event",
        ]
    );
    let again = harness.engine.fork(&id, &tree[2].id).await.unwrap();
    assert!(again.conversation.title.starts_with("F2: "));
}

#[tokio::test]
async fn delete_removes_rows_and_files_and_refuses_a_foreign_head() {
    let harness = Harness::new().await;
    let id = answered(&harness).await;
    let other = harness.conversation().await;
    let head = harness.engine.tree(&id).await.unwrap()[0].id.clone();
    let foreign = harness.engine.select_head(&other, Some(head.clone())).await;
    assert!(foreign.is_err());
    harness.engine.select_head(&id, Some(head)).await.unwrap();
    harness.engine.delete_conversation(&id).await.unwrap();
    assert!(harness.engine.snapshot(&id).await.is_err());
    let target = PreviewTarget::Saved(id);
    assert!(harness.engine.preview_system_prompt(target).await.is_err());
    harness
        .engine
        .delete_project(&harness.project_id)
        .await
        .unwrap();
    assert!(harness.engine.list_projects().await.unwrap().is_empty());
}
