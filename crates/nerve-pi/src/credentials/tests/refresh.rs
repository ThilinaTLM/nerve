//! The real sidecar refreshing through the leases, against a fake token server.

use super::*;
use crate::sidecar::Sidecar;
use crate::test_support::{real_sidecar, token_server};
use nerve_storage::secrets::SecretStore;
use std::sync::atomic::Ordering;

#[tokio::test]
async fn one_refresh_serves_concurrent_requests_and_none_is_sent_with_refresh_off() {
    let (url, requests) = token_server().await;
    let model = json!({ "id": "m", "provider": "nerve-test-oauth",
        "api": "openai-completions", "baseUrl": "http://127.0.0.1:1" });
    let expired = json!({ "type": "oauth", "access": "old-access",
        "refresh": "old-refresh", "expires": 1 });

    for refresh in [true, false] {
        let home = tempfile::tempdir().unwrap();
        let store = Arc::new(CredentialStore::new(SecretStore::new(home.path())));
        let lease = store.lease("nerve-test-oauth").await.unwrap();
        store
            .commit(&lease.id, Some(expired.clone()))
            .await
            .unwrap();
        let effects = Arc::new(crate::test_support::Recorder::default());
        let path = home.path().join("cache/models.json");
        let host = BridgeHost::new(store.clone(), path, effects.clone());
        let (_bundle, mut config) = real_sidecar();
        config.env = vec![("NERVE_TEST_OAUTH_URL".into(), url.clone())];
        config.test_providers = true;
        config.oauth_refresh = refresh;
        let sidecar = Sidecar::start(config, Arc::new(host));
        let resolve = || {
            let params = json!({ "model": model });
            sidecar.call("auth.resolve", params, CancellationToken::new())
        };
        let (first, second) = tokio::join!(resolve(), resolve());
        if refresh {
            assert_eq!(first.unwrap()["apiKey"], "access-1");
            assert_eq!(second.unwrap()["apiKey"], "access-1");
            let stored = store.read("nerve-test-oauth").await.unwrap().unwrap();
            assert_eq!(stored["refresh"], "refresh-1");
        } else {
            let error = first.unwrap_err();
            assert!(
                matches!(&error, crate::sidecar::CallError::Remote(error) if error.code == ErrorCode::Oauth),
                "{error:?}"
            );
            assert!(second.is_err());
            assert_eq!(
                store.read("nerve-test-oauth").await.unwrap(),
                Some(expired.clone())
            );
        }
        // One refresh, reported as nothing else.
        let expected: &[&str] = match refresh {
            true => &["credential_refreshed Provider(\"nerve-test-oauth\")"],
            false => &[],
        };
        assert_eq!(effects.take(), expected);
        sidecar.shutdown().await;
        assert_eq!(store.oldest_lease(), None);
        assert_eq!(requests.load(Ordering::SeqCst), 1);
    }
}
