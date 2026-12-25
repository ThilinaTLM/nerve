use std::collections::HashSet;

use serde_json::json;

use super::*;

fn entry(message: &str) -> Entry {
    Entry::new(ApplicationLogLevel::Info, "test", message)
}

async fn messages(store: &LogStore, query: ApplicationLogQuery) -> (Vec<String>, bool) {
    let page = store.query(query).await.unwrap();
    let names = page.logs.into_iter().map(|log| log.message).collect();
    (names, page.has_more_before)
}

#[tokio::test]
async fn pages_backwards_and_forwards_and_continues_numbering() {
    let home = tempfile::tempdir().unwrap();
    let store = LogStore::open(home.path().join("logs"), 14).await.unwrap();
    for message in ["one", "two", "three"] {
        store.write(entry(message), false);
    }
    let query = ApplicationLogQuery {
        limit: Some(2),
        ..Default::default()
    };
    assert_eq!(
        messages(&store, query).await,
        (vec!["two".into(), "three".into()], true)
    );
    let before = ApplicationLogQuery {
        before_seq: Some(2),
        ..Default::default()
    };
    assert_eq!(messages(&store, before).await, (vec!["one".into()], false));
    let since = ApplicationLogQuery {
        since_seq: Some(1),
        contains: Some("THR".into()),
        ..Default::default()
    };
    assert_eq!(messages(&store, since).await.0, vec!["three"]);

    let reopened = LogStore::open(home.path().join("logs"), 14).await.unwrap();
    reopened.write(entry("four"), false);
    let page = reopened.query(Default::default()).await.unwrap();
    assert_eq!(page.next_cursor, 4);
}

#[tokio::test]
async fn redacts_secrets_and_removes_records() {
    let home = tempfile::tempdir().unwrap();
    let store = LogStore::open(home.path().join("logs"), 14).await.unwrap();
    let mut secret = entry("secret");
    secret.conversation_id = Some("conv_a".into());
    secret.context = json!({"apiKey": "k", "nested": {"private-key": "p", "ok": 1}})
        .as_object()
        .cloned();
    store.write(secret, false);
    store.write(entry("kept"), false);
    let page = store.query(Default::default()).await.unwrap();
    assert_eq!(
        serde_json::to_value(&page.logs[0].context).unwrap(),
        json!({"apiKey": "[Redacted]", "nested": {"private-key": "[Redacted]", "ok": 1}})
    );
    store
        .forget_conversations(HashSet::from(["conv_a".to_owned()]))
        .await
        .unwrap();
    assert_eq!(messages(&store, Default::default()).await.0, vec!["kept"]);
    let pruned = store.prune(Default::default()).await.unwrap();
    assert_eq!((pruned.pruned, pruned.remaining), (1, 0));
}
