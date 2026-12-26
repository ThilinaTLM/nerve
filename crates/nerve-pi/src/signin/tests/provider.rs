use super::*;
use crate::catalog::Catalog;
use crate::credentials::{BridgeHost, CredentialStore};
use crate::test_support::{Recorder, real_sidecar, token_server};
use nerve_storage::secrets::SecretStore;
use std::time::Duration;

async fn until(flows: &SignInService, id: &str, ready: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..2000 {
        let info = flows.get(id).await.unwrap();
        if ready(&info) {
            return info;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!(
        "the flow did not get there: {}",
        flows.get(id).await.unwrap()
    );
}

#[tokio::test]
async fn signs_in_through_the_real_sidecar_and_stores_the_credential() {
    let (url, requests) = token_server().await;
    let (_bundle, mut config) = real_sidecar();
    config.env = vec![("NERVE_TEST_OAUTH_URL".into(), url)];
    config.test_providers = true;
    let home = tempfile::tempdir().unwrap();
    let secrets = SecretStore::new(home.path());
    let store = Arc::new(CredentialStore::new(secrets.clone()));
    let recorded = Arc::new(Recorder::default());
    let path = home.path().join("cache/models.json");
    let host = BridgeHost::new(store.clone(), path, recorded.clone());
    let sidecar = Arc::new(Sidecar::start(config, Arc::new(host)));
    let catalog = Arc::new(Catalog::default());
    let credentials = Arc::new(ProviderCredentials::new(
        store.clone(),
        secrets.clone(),
        sidecar.clone(),
        catalog.clone(),
        recorded.clone(),
    ));
    credentials.reload_catalog().await.unwrap();
    let flows = SignInService::new(recorded.clone());

    let missing = sign_in_provider(&flows, credentials.clone(), recorded.clone(), "groq").await;
    assert_eq!(missing.unwrap_err().code, "OAUTH_PROVIDER_NOT_FOUND");
    let info = sign_in_provider(
        &flows,
        credentials.clone(),
        recorded.clone(),
        "nerve-test-oauth",
    )
    .await
    .unwrap();
    let id = info["flowId"].as_str().unwrap().to_owned();
    let info = until(&flows, &id, |info| {
        info["interaction"]["manualEntry"].is_object()
    })
    .await;
    let device = credentials.device_id().await.unwrap();
    let url = info["interaction"]["authorizationUrl"].as_str().unwrap();
    assert!(url.ends_with(&device), "{url}");
    let manual = &info["interaction"]["manualEntry"];
    assert_eq!(manual["acceptedInput"], "authorization_input");
    let answer = super::super::service::FlowResponse::ManualRedirect {
        interaction_id: manual["interactionId"].as_str().unwrap().to_owned(),
        value: "the-code".to_owned(),
    };
    flows.respond(&id, answer).await.unwrap();
    until(&flows, &id, |info| info["state"] == "succeeded").await;
    assert_eq!(requests.load(std::sync::atomic::Ordering::SeqCst), 1);
    let stored = store.read("nerve-test-oauth").await.unwrap().unwrap();
    assert_eq!(stored["access"], "access-1");
    let entries = || recorded.0.lock().unwrap().clone();
    for _ in 0..200 {
        if entries()
            .last()
            .is_some_and(|last| last == "providers.catalog_changed")
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let after: Vec<_> = entries()
        .into_iter()
        .skip_while(|entry| entry != "provider_signed_in nerve-test-oauth")
        .collect();
    assert_eq!(
        after,
        [
            "provider_signed_in nerve-test-oauth",
            "auth.oauth_login_succeeded",
            "auth.providers_changed",
            "providers.catalog_changed",
        ]
    );
    sidecar.shutdown().await;
}
