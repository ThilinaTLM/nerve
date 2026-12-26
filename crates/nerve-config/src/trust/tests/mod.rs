use nerve_contracts::TrustedResourceKind as Kind;
use serde_json::json;

use super::*;

pub(crate) async fn trust_store(dir: &std::path::Path) -> (Db, TrustStore) {
    let db = Db::open(dir.join("core.sqlite"), std::sync::Arc::new(|_| {})).unwrap();
    let store = TrustStore::load(db.clone()).await.unwrap();
    (db, store)
}

fn decision(key: &str, bytes: &str, status: &str) -> TrustDecision {
    schema::decode(&json!({
        "kind": "permissions",
        "projectId": null,
        "resourceKey": key,
        "name": null,
        "contentDigest": bytes_digest(bytes.as_bytes()),
        "status": status,
    }))
    .unwrap()
}

#[tokio::test]
async fn decisions_are_mirrored_and_keep_grants() {
    let dir = tempfile::tempdir().unwrap();
    let (db, store) = trust_store(dir.path()).await;
    let before = store.generation().get();
    let mut first = decision("/a", "one", "trusted");
    first.grants = Some(Some(schema::decode(&json!({"items": ["x"]})).unwrap()));
    let row = store.decide(first, None).await.unwrap();
    assert!(store.generation().get() > before);
    let digest = bytes_digest(b"one");
    assert_eq!(
        store.state(Kind::Permissions, None, "/a", &digest),
        TrustState::Trusted
    );
    assert_eq!(
        store.state(Kind::Permissions, None, "/a", "sha256:00"),
        TrustState::NeedsReview
    );
    let changed = store
        .decide(decision("/a", "two", "rejected"), None)
        .await
        .unwrap();
    assert_eq!(
        (changed.id.clone(), &changed.grants),
        (row.id.clone(), &row.grants)
    );
    assert_eq!(
        store.state(Kind::Permissions, None, "/a", &digest),
        TrustState::Declined
    );
    let reloaded = TrustStore::load(db).await.unwrap();
    assert_eq!(reloaded.list(None, None).unwrap(), vec![changed.clone()]);
    store.delete(changed.id).await.unwrap();
    assert!(store.list(None, None).unwrap().is_empty());
}

/// A later decision changes its row where it is: rows keep the order they were first written in.
#[tokio::test]
async fn a_repeated_decision_keeps_the_row_position() {
    let dir = tempfile::tempdir().unwrap();
    let (db, store) = trust_store(dir.path()).await;
    for (key, bytes) in [("/a", "one"), ("/b", "one"), ("/a", "two")] {
        store
            .decide(decision(key, bytes, "trusted"), None)
            .await
            .unwrap();
    }
    let keys = db
        .call(|session| {
            let mut statement = session
                .conn()
                .prepare("SELECT resource_key FROM trusted_resource ORDER BY rowid")?;
            let keys = statement.query_map([], |row| row.get::<_, String>(0))?;
            Ok::<_, ConfigError>(keys.collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .await
        .unwrap();
    assert_eq!(keys, ["/a", "/b"]);
    // The same for the approval a Nerve edit carries over.
    let path = dir.path().join("permissions.json");
    let key = path.to_string_lossy().into_owned();
    std::fs::write(&path, "one").unwrap();
    store
        .decide(decision(&key, "one", "trusted"), None)
        .await
        .unwrap();
    store
        .decide(decision("/c", "one", "trusted"), None)
        .await
        .unwrap();
    edit(&store, &path, "two").await;
    let last = db
        .call(|session| {
            let sql = "SELECT resource_key FROM trusted_resource ORDER BY rowid DESC LIMIT 1";
            Ok::<_, ConfigError>(
                session
                    .conn()
                    .query_row(sql, [], |row| row.get::<_, String>(0))?,
            )
        })
        .await
        .unwrap();
    assert_eq!(last, "/c");
}

async fn edit(store: &TrustStore, path: &std::path::Path, next: &str) {
    store
        .trusted_write(Kind::Permissions, None, path, async |_| {
            std::fs::write(path, next).unwrap();
            Ok::<_, ConfigError>(Some(next.as_bytes().to_vec()))
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn a_nerve_edit_keeps_trust_only_of_what_was_trusted() {
    let dir = tempfile::tempdir().unwrap();
    let (_db, store) = trust_store(dir.path()).await;
    let path = dir.path().join("permissions.json");
    let key = path.to_string_lossy().into_owned();
    let state = |text: &str| {
        store.state(
            Kind::Permissions,
            None,
            &key,
            &bytes_digest(text.as_bytes()),
        )
    };
    // A new file written through Nerve is trusted.
    edit(&store, &path, "one").await;
    assert_eq!(state("one"), TrustState::Trusted);
    edit(&store, &path, "two").await;
    assert_eq!(state("two"), TrustState::Trusted);
    // A hand edit made before the save is never blessed.
    std::fs::write(&path, "hand").unwrap();
    edit(&store, &path, "three").await;
    assert_eq!(state("three"), TrustState::NeedsReview);
    // A declined file stays declined, also when recreated.
    store
        .decide(decision(&key, "three", "rejected"), None)
        .await
        .unwrap();
    std::fs::remove_file(&path).unwrap();
    edit(&store, &path, "four").await;
    assert_eq!(state("four"), TrustState::Declined);
    // A decision made during the write stands.
    store
        .decide(decision(&key, "four", "trusted"), None)
        .await
        .unwrap();
    let commit = store
        .capture(Kind::Permissions, None, &path, Some(b"four"))
        .unwrap()
        .unwrap();
    std::fs::write(&path, "five").unwrap();
    store
        .decide(decision(&key, "four", "rejected"), None)
        .await
        .unwrap();
    commit.commit(&path, b"five").await.unwrap();
    assert_eq!(state("five"), TrustState::Declined);
}

#[tokio::test]
async fn a_file_recreated_or_removed_through_nerve() {
    let dir = tempfile::tempdir().unwrap();
    let (_db, store) = trust_store(dir.path()).await;
    let path = dir.path().join("permissions.json");
    let key = path.to_string_lossy().into_owned();
    let row = || store.find(Kind::Permissions, None, &key).unwrap();
    // A file that exists without a decision gets none.
    std::fs::write(&path, "old").unwrap();
    edit(&store, &path, "new").await;
    assert!(row().is_none());
    // A trusted file deleted outside Nerve: bytes someone else puts there while Nerve
    // writes are not approved, and recreating it through Nerve is.
    store
        .decide(decision(&key, "deleted", "trusted"), None)
        .await
        .unwrap();
    std::fs::remove_file(&path).unwrap();
    store
        .trusted_write(Kind::Permissions, None, &path, async |_| {
            std::fs::write(&path, "theirs").unwrap();
            Ok::<_, ConfigError>(Some(b"ours".to_vec()))
        })
        .await
        .unwrap();
    assert_eq!(row().unwrap().content_digest, bytes_digest(b"deleted"));
    std::fs::remove_file(&path).unwrap();
    edit(&store, &path, "new").await;
    assert_eq!(row().unwrap().content_digest, bytes_digest(b"new"));
    store
        .revoke(Kind::Permissions, None, vec![key.clone()])
        .await
        .unwrap();
    assert!(row().is_none());
}
