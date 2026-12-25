//! Titles, references and cache warming around a run.

use super::fakes::{Harness, text};
use nerve_contracts::ConversationStatus;
use std::sync::atomic::Ordering;

#[tokio::test]
async fn a_new_conversation_is_named_and_collects_references() {
    let harness = Harness::new().await;
    *harness.fakes.title.lock().unwrap() = Some("Settings focus fix".into());
    let id = harness.conversation().await;
    harness.respond(text("done"));
    harness
        .prompt(&id, "one", "Fix the settings focus, see acme/api#3")
        .await;
    let named = harness
        .until(&id, |s| s.conversation.title == "Settings focus fix")
        .await;
    assert_eq!(named.conversation.id, id);
    let mut references = serde_json::Value::Null;
    for _ in 0..1000 {
        let key = id.clone();
        let summary = harness
            .engine
            .read_db(move |db| crate::store::conversations::summary(db, &key))
            .await
            .unwrap();
        references = serde_json::to_value(summary).unwrap()["references"].clone();
        if references.as_array().is_some_and(|list| !list.is_empty()) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(references[0]["resourceKey"], "github.com/acme/api#3");
}

#[tokio::test]
async fn an_idle_conversation_keeps_its_cache_warm_until_paused() {
    let harness = Harness::new().await;
    harness.fakes.warm.store(true, Ordering::SeqCst);
    let id = harness.conversation().await;
    let mut answer = text("done");
    answer["usage"]["input"] = 100.into();
    harness.respond(answer);
    harness.prompt(&id, "one", "go").await;
    harness
        .until(&id, |s| {
            s.conversation.status == ConversationStatus::Idle && s.last_sequence >= 7
        })
        .await;
    harness.engine.pause(&id).await.unwrap();
    let warmed = harness.history(&id).await;
    assert_eq!(warmed.last().map(String::as_str), Some("system_event"));
    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    assert_eq!(harness.history(&id).await.len(), warmed.len());
}
