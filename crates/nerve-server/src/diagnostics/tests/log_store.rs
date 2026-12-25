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

async fn open(home: &tempfile::TempDir) -> LogStore {
    LogStore::open(home.path().join("logs"), 14).await.unwrap()
}

fn warn(message: &str) -> Entry {
    Entry::new(ApplicationLogLevel::Warn, "test", message)
}

async fn seqs(store: &LogStore, query: ApplicationLogQuery) -> (Vec<u64>, u64, bool) {
    let page = store.query(query).await.unwrap();
    let seqs = page.logs.iter().map(|log| log.seq).collect();
    (seqs, page.next_cursor, page.has_more_before)
}

fn page(limit: u64) -> ApplicationLogQuery {
    ApplicationLogQuery {
        limit: Some(limit),
        ..Default::default()
    }
}

#[tokio::test]
async fn applies_retention_to_dated_daemon_and_desktop_logs() {
    let home = tempfile::tempdir().unwrap();
    let logs = home.path().join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    let names = [
        "application-2000-01-01.jsonl",
        "desktop-2000-01-01.jsonl",
        "desktop-2999-01-01.jsonl",
    ];
    for name in names {
        std::fs::write(logs.join(name), "").unwrap();
    }
    open(&home).await.flush().await;
    let left: Vec<_> = names.iter().map(|name| logs.join(name).exists()).collect();
    assert_eq!(left, [false, false, true]);
}

#[tokio::test]
async fn keeps_errors_and_filters_by_level_and_cursor() {
    let home = tempfile::tempdir().unwrap();
    let store = open(&home).await;
    store.write(entry("debug message"), false);
    let mut failed = warn("warn message");
    failed.error = Some(nerve_contracts::ApplicationLogError {
        name: Some("TypeError".into()),
        message: "kaput".into(),
        stack: Some("at fetch".into()),
        cause: None,
    });
    store.write(failed, false);
    let warnings = ApplicationLogQuery {
        level: Some(ApplicationLogLevel::Warn),
        ..Default::default()
    };
    let found = store.query(warnings).await.unwrap().logs;
    assert_eq!(found.len(), 1);
    let error = found[0].error.as_ref().unwrap();
    assert_eq!(
        (error.message.as_str(), error.stack.as_deref()),
        ("kaput", Some("at fetch"))
    );
    let since = ApplicationLogQuery {
        since_seq: Some(found[0].seq),
        ..Default::default()
    };
    assert!(seqs(&store, since).await.0.is_empty());
}

#[tokio::test]
async fn pages_older_records_without_gaps_or_duplicates() {
    let home = tempfile::tempdir().unwrap();
    let store = open(&home).await;
    for index in 1..=7 {
        store.write(entry(&format!("message {index}")), false);
    }
    let (latest, _, more) = seqs(&store, page(3)).await;
    assert_eq!((latest, more), (vec![5, 6, 7], true));
    let older = |before| ApplicationLogQuery {
        before_seq: Some(before),
        ..page(3)
    };
    let (middle, _, more) = seqs(&store, older(5)).await;
    assert_eq!((middle, more), (vec![2, 3, 4], true));
    let (oldest, _, more) = seqs(&store, older(2)).await;
    assert_eq!((oldest, more), (vec![1], false));
}

#[tokio::test]
async fn pages_across_other_records_and_does_not_skip_newer_batches() {
    let home = tempfile::tempdir().unwrap();
    let store = open(&home).await;
    for index in 1..=8 {
        let message = format!("record {index}");
        let record = if index % 2 == 0 {
            warn(&message)
        } else {
            entry(&message)
        };
        store.write(record, false);
    }
    let warnings = ApplicationLogQuery {
        level: Some(ApplicationLogLevel::Warn),
        ..page(2)
    };
    let (latest, _, more) = seqs(&store, warnings.clone()).await;
    assert_eq!((latest, more), (vec![6, 8], true));
    let older = ApplicationLogQuery {
        before_seq: Some(6),
        ..warnings
    };
    assert_eq!(seqs(&store, older).await.0, [2, 4]);
    let newer = |since| ApplicationLogQuery {
        since_seq: Some(since),
        ..page(3)
    };
    let (first, cursor, _) = seqs(&store, newer(0)).await;
    assert_eq!(first, [1, 2, 3]);
    assert_eq!(seqs(&store, newer(cursor)).await.0, [4, 5, 6]);
}

#[tokio::test]
async fn prunes_everything_or_only_the_matches_and_numbers_on() {
    let home = tempfile::tempdir().unwrap();
    let store = open(&home).await;
    let tagged = |level, message: &str, tag: &str| {
        let mut record = Entry::new(level, "test", message);
        record.context = json!({ "tag": tag }).as_object().cloned();
        record
    };
    store.write(tagged(ApplicationLogLevel::Info, "keep me", "alpha"), false);
    store.write(tagged(ApplicationLogLevel::Warn, "drop me", "beta"), false);
    store.write(tagged(ApplicationLogLevel::Warn, "keep warning", "alpha"), false);
    let request = serde_json::from_value(json!({ "level": "warn", "contains": "beta" }));
    let response = store.prune(request.unwrap()).await.unwrap();
    assert_eq!((response.pruned, response.remaining), (1, 2));
    assert_eq!(
        messages(&store, Default::default()).await.0,
        ["keep me", "keep warning"]
    );

    let response = store.prune(Default::default()).await.unwrap();
    assert_eq!((response.pruned, response.remaining), (2, 0));
    store.write(warn("after prune"), false);
    let (after, ..) = seqs(&store, Default::default()).await;
    assert_eq!(after.len(), 1);
    assert!(after[0] > 2, "{after:?}");
}

#[tokio::test]
async fn numbers_on_from_the_newest_day() {
    let home = tempfile::tempdir().unwrap();
    let logs = home.path().join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    let record = |seq: u64, day: &str| {
        let record = json!({
            "seq": seq, "id": format!("log_{seq}"), "ts": format!("{day}T00:00:00.000Z"),
            "level": "info", "source": "orchestrator", "component": "test",
            "message": format!("message {seq}"),
        });
        format!("{record}\n")
    };
    // Far in the future, so that retention keeps them.
    let first = logs.join("application-2999-01-01.jsonl");
    std::fs::write(first, record(1, "2999-01-01")).unwrap();
    let second: String = (2..=4).map(|seq| record(seq, "2999-01-02")).collect();
    std::fs::write(logs.join("application-2999-01-02.jsonl"), second).unwrap();
    let store = open(&home).await;
    store.write(entry("after restart"), false);
    let found = store.query(Default::default()).await.unwrap().logs;
    assert!(
        found
            .iter()
            .any(|log| log.seq == 5 && log.message == "after restart"),
        "{found:?}"
    );
}

#[tokio::test]
async fn forgetting_a_conversation_keeps_the_order_and_unreadable_lines() {
    let home = tempfile::tempdir().unwrap();
    let store = open(&home).await;
    let of = |message: &str, conversation: &str| {
        let mut record = entry(message);
        record.conversation_id = Some(conversation.into());
        record
    };
    store.write(of("before cleanup", "conv_remove"), false);
    store.write(of("keep before", "conv_keep"), false);
    let removed = HashSet::from(["conv_remove".to_owned()]);
    // Submitted in order: the append after the cleanup stays.
    let cleanup = store.forget_conversations(removed.clone());
    let after = async { store.write(of("after cleanup", "conv_remove"), false) };
    let (cleaned, ()) = tokio::join!(cleanup, after);
    cleaned.unwrap();
    assert_eq!(
        messages(&store, Default::default()).await.0,
        ["keep before", "after cleanup"]
    );

    let path = home.path().join("logs/application-2999-01-01.jsonl");
    let mut lines: String = (0..5000)
        .map(|index| {
            let id = if index % 2 == 1 {
                "conv_keep"
            } else {
                "conv_remove"
            };
            format!("{}\n", json!({ "conversationId": id, "index": index }))
        })
        .collect();
    lines.push_str("malformed diagnostic line\n");
    std::fs::write(&path, lines).unwrap();
    store.forget_conversations(removed).await.unwrap();
    let kept = std::fs::read_to_string(&path).unwrap();
    let kept: Vec<_> = kept.trim_end().lines().collect();
    assert_eq!(kept.len(), 2501);
    assert_eq!(kept.last(), Some(&"malformed diagnostic line"));
    assert!(
        kept[..2500]
            .iter()
            .all(|line| line.contains("conv_keep"))
    );
}
