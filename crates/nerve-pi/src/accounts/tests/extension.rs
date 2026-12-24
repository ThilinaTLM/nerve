use super::*;
use crate::test_support::fake_service;
use std::sync::Mutex;

/// Answers each operation with a fixed value and records its first `http` call.
struct Runtime {
    result: Mutex<Result<Value, String>>,
    fetch: Mutex<Option<Value>>,
    fetched: Mutex<Option<Result<Value, ServiceError>>>,
}

impl CredentialRuntime for Runtime {
    fn run(&self, run: CredentialRun) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(async move {
            let fetch = self.fetch.lock().unwrap().take();
            if let (Some(request), Some(http)) = (fetch, &run.services.http) {
                let answer = http.request(&request).await;
                *self.fetched.lock().unwrap() = Some(answer);
            }
            self.result.lock().unwrap().clone()
        })
    }
}

fn runtime(result: Result<Value, String>) -> Arc<Runtime> {
    Arc::new(Runtime {
        result: Mutex::new(result),
        fetch: Mutex::default(),
        fetched: Mutex::default(),
    })
}

fn provider(runtime: Arc<Runtime>) -> ExtensionProvider {
    ExtensionProvider::new(runtime, UrlGuard::default(), true)
}

fn account(origin: &str) -> ProviderAccount {
    let fields = json!({ "siteUrl": origin });
    ProviderAccount {
        id: "a".into(),
        kind: Arc::new(json!({ "kind": "svc", "label": "Service",
            "signInOrigins": ["{siteUrl}"] })),
        fields: fields.as_object().unwrap().clone(),
        credentials: Some(Arc::new(CredentialCode {
            extension_id: "ext".into(),
            bundle: String::new(),
            sha256: "hash".into(),
            operations: vec!["signIn".into(), "refresh".into(), "apply".into()],
        })),
    }
}

#[tokio::test]
async fn sign_in_needs_the_user_or_returns_a_credential() {
    let secrets = BTreeMap::new();
    let account = account("https://svc.test");
    let asking = provider(runtime(Err(NEEDS_USER_MESSAGE.into())));
    let outcome = asking.sign_in(&account, &secrets, None).await.unwrap();
    assert!(matches!(outcome, Outcome::NeedsSignIn(Some(_))));
    let answering = provider(runtime(Ok(json!({ "state": { "t": 1 },
        "expiresAt": 1_767_225_600_000_i64,
        "identity": { "user": "me", "bad key": "x", "n": 1 } }))));
    let Outcome::Ready(ready) = answering.sign_in(&account, &secrets, None).await.unwrap() else {
        panic!("not ready");
    };
    assert_eq!(
        ready.expires_at.as_deref(),
        Some("2026-01-01T00:00:00.000Z")
    );
    assert_eq!(
        ready.identity.unwrap(),
        BTreeMap::from([("user".to_owned(), "me".to_owned())])
    );
    assert_eq!(ready.code_hash.as_deref(), Some("hash"));
}

#[tokio::test]
async fn refresh_keeps_the_credential_when_it_cannot_tell() {
    let account = account("https://svc.test");
    let credential = CredentialBlob::new(BTreeMap::new());
    for result in [Err("boom".into()), Ok(json!({ "nothing": true }))] {
        let provider = provider(runtime(result));
        let refreshed = provider.refresh(&account, &credential, CancellationToken::new());
        assert!(matches!(refreshed.await, Err(ProviderError::Transient(_))));
    }
    let provider = provider(runtime(Ok(json!({ "needsSignIn": true }))));
    let refreshed = provider.refresh(&account, &credential, CancellationToken::new());
    assert_eq!(
        refreshed.await.unwrap(),
        Outcome::NeedsSignIn(Some("Sign in again.".into()))
    );
}

#[test]
fn apply_may_only_add_credential_headers() {
    let applied = valid_applied(&json!({ "headers": { "Authorization": "x" },
        "query": { "sig": "1" }, "url": "https://elsewhere.test" }))
    .unwrap();
    assert_eq!(applied.headers["authorization"], "x");
    assert_eq!(applied.query["sig"], "1");
    for header in ["Host", "Proxy-Authorization", "bad header"] {
        assert!(valid_applied(&json!({ "headers": { header: "x" } })).is_err());
    }
    assert!(valid_applied(&json!({ "headers": { "a": "x\ny" } })).is_err());
}

#[tokio::test]
async fn http_reaches_only_the_sign_in_origins() {
    let origin = fake_service(|hit| (200, json!({ "body": hit.body }))).await;
    let run = runtime(Ok(json!({ "state": null })));
    *run.fetch.lock().unwrap() = Some(json!({ "url": format!("{origin}/token"),
        "method": "post", "body": { "form": { "a": 1 } } }));
    let provider = provider(run.clone());
    let account = account(&origin);
    let secrets = BTreeMap::new();
    provider.sign_in(&account, &secrets, None).await.unwrap();
    let answer = run.fetched.lock().unwrap().take().unwrap().unwrap();
    assert_eq!(answer["status"], 200);
    assert_eq!(answer["body"]["body"], "a=1");

    *run.fetch.lock().unwrap() = Some(json!({ "url": "https://elsewhere.test/" }));
    provider.sign_in(&account, &secrets, None).await.unwrap();
    let refused = run.fetched.lock().unwrap().take().unwrap().unwrap_err();
    assert_eq!(refused.code, "DENIED");
}

#[test]
fn a_star_is_one_host_label() {
    let url = |text: &str| Url::parse(text).unwrap();
    assert!(origin_matches(
        &url("https://a.svc.test/x"),
        "https://*.svc.test"
    ));
    assert!(!origin_matches(
        &url("https://a.b.svc.test"),
        "https://*.svc.test"
    ));
    assert!(!origin_matches(
        &url("http://a.svc.test"),
        "https://*.svc.test"
    ));
    assert!(origin_matches(&url("http://anything.test"), "*"));
}
