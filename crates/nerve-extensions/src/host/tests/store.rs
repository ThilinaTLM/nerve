use super::*;

#[tokio::test]
async fn keeps_revisions_and_refuses_stale_writes() {
    let dir = tempfile::tempdir().unwrap();
    let store = ExtensionStore::new(dir.path().to_owned(), |id| id == "p1");
    let scope = Scope {
        extension_id: "acme",
        project_id: "p1",
    };
    assert_eq!(store.set(scope, "a", &json!({ "n": 1 }), None).await, Ok(1));
    assert_eq!(store.set(scope, "a", &json!(2), Some(1)).await, Ok(2));
    let stale = store.set(scope, "a", &json!(3), Some(1)).await.unwrap_err();
    assert_eq!(stale.message, "Key 'a' is at revision 2, not 1.");
    let keys = store.keys(scope, "").await.unwrap();
    assert_eq!(keys, [json!({ "key": "a", "revision": 2, "size": 1 })]);
    store.delete(scope, "a", None).await.unwrap();
    assert_eq!(store.get(scope, "a").await, Ok(None));
    let other = Scope {
        extension_id: "acme",
        project_id: "p2",
    };
    let missing = store.get(other, "a").await.unwrap_err();
    assert_eq!(missing.code, Some(ErrorCode::NotFound));
}
