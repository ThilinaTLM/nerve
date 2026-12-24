use super::*;

fn store() -> (tempfile::TempDir, Arc<CredentialStore>) {
    let home = tempfile::tempdir().unwrap();
    let store = Arc::new(CredentialStore::new(SecretStore::new(home.path())));
    (home, store)
}

fn oauth(access: &str) -> Value {
    json!({ "type": "oauth", "access": access, "refresh": "r", "expires": 1, "extra": "kept" })
}

#[tokio::test]
async fn one_kind_replaces_the_other_under_the_released_names() {
    let (home, store) = store();
    let secrets = SecretStore::new(home.path());
    store.set_api_key("openai", "key").await.unwrap();
    assert_eq!(
        secrets.get("provider:openai:apiKey").await.unwrap(),
        Some("key".into())
    );
    let lease = store.lease("openai").await.unwrap();
    store.commit(&lease.id, Some(oauth("a"))).await.unwrap();
    assert_eq!(secrets.list().await.unwrap(), ["provider:openai:oauth"]);
    assert_eq!(store.read("openai").await.unwrap(), Some(oauth("a")));
    assert_eq!(store.stored("openai").await.unwrap(), Some("a".into()));
    assert_eq!(
        store.list().await.unwrap(),
        [("openai".to_owned(), CredentialType::Oauth)]
    );
    store.delete("openai").await.unwrap();
    assert_eq!(store.read("openai").await.unwrap(), None);
}

#[tokio::test]
async fn an_invalid_sign_in_falls_back_to_the_key_and_an_empty_key_is_refused() {
    let (home, store) = store();
    let secrets = SecretStore::new(home.path());
    secrets
        .set("provider:p:oauth", r#"{"type":"oauth"}"#)
        .await
        .unwrap();
    secrets.set("provider:p:apiKey", "key").await.unwrap();
    assert_eq!(
        store.read("p").await.unwrap(),
        Some(json!({ "type": "api_key", "key": "key" }))
    );
    let error = store.set_api_key("p", "").await.unwrap_err();
    assert_eq!(error.0, "API-key credential for p has no key");
}

#[tokio::test]
async fn a_lease_keeps_other_writers_of_the_provider_waiting() {
    let (_home, store) = store();
    let lease = store.lease("p").await.unwrap();
    assert!(store.oldest_lease().is_some());
    store.set_api_key("other", "k").await.unwrap();
    let writer = tokio::spawn({
        let store = store.clone();
        async move { store.set_api_key("p", "later").await }
    });
    tokio::task::yield_now().await;
    assert!(!writer.is_finished());
    assert_eq!(
        store.commit(&lease.id, Some(oauth("new"))).await.unwrap(),
        Some(oauth("new"))
    );
    writer.await.unwrap().unwrap();
    assert_eq!(store.stored("p").await.unwrap(), Some("later".into()));
    assert!(store.commit(&lease.id, None).await.is_err());
    assert_eq!(store.oldest_lease(), None);
}
