use super::*;
use crate::accounts::provider::Ready;
use crate::accounts::repository::{self, AccountRow, AccountStatus, NewAccount};
use crate::accounts::vault::{AccountState, CredentialVault, Definitions, VaultError};
use crate::test_support::fake_service;
use nerve_storage::db::Db;
use nerve_storage::secrets::MasterKey;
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

/// The other cases of `extension-credential-provider.test.ts`. What the code itself does
/// with `ctx` runs in the sandbox of `nerve-extensions`; here the runtime answers for it.
fn code(operations: &[&str], sha256: &str) -> Arc<CredentialCode> {
    Arc::new(CredentialCode {
        extension_id: "demo".into(),
        bundle: String::new(),
        sha256: sha256.into(),
        operations: operations.iter().map(|name| (*name).to_owned()).collect(),
    })
}

#[tokio::test]
async fn sign_in_keeps_the_state_expiry_short_identity_and_string_scopes() {
    let answering = provider(runtime(Ok(json!({ "state": { "access": "tok-1" },
        "expiresAt": 4_102_444_800_000_i64,
        "identity": { "login": "octo", "bad": "x\ny", "n": 5 },
        "grantedScopes": ["a", 1] }))));
    let account = account("https://svc.test");
    let secrets = BTreeMap::from([("token".to_owned(), "s3cr3t".to_owned())]);
    let outcome = answering.sign_in(&account, &secrets, None).await.unwrap();
    assert_eq!(
        outcome,
        Outcome::Ready(Ready {
            state: Some(json!({ "access": "tok-1" })),
            expires_at: Some("2100-01-01T00:00:00.000Z".into()),
            identity: Some(BTreeMap::from([("login".to_owned(), "octo".to_owned())])),
            granted_scopes: Some(vec!["a".to_owned()]),
            code_hash: Some("hash".into()),
        })
    );
    let asking = provider(runtime(Err(NEEDS_USER_MESSAGE.into())));
    let outcome = asking.sign_in(&account, &secrets, None).await.unwrap();
    assert_eq!(
        outcome,
        Outcome::NeedsSignIn(Some("Sign in from the Accounts page.".into()))
    );
}

#[tokio::test]
async fn http_does_not_follow_redirects_and_guards_private_addresses() {
    let origin = fake_service(|_| (302, json!({}))).await;
    let account = account(&origin);
    let secrets = BTreeMap::new();
    for allow_private in [true, false] {
        let run = runtime(Ok(json!({ "state": null })));
        *run.fetch.lock().unwrap() = Some(json!({ "url": format!("{origin}/r") }));
        let provider = ExtensionProvider::new(run.clone(), UrlGuard::default(), allow_private);
        provider.sign_in(&account, &secrets, None).await.unwrap();
        let answer = run.fetched.lock().unwrap().take().unwrap();
        match answer {
            Ok(answer) => assert!(allow_private && answer["status"] == 302, "{answer}"),
            Err(error) => {
                assert!(!allow_private, "{error}");
                assert!(error.message.contains("blocked by host policy"), "{error}");
            }
        }
    }
}

#[tokio::test]
async fn refresh_takes_the_verdict_hides_what_was_thrown_and_needs_the_operation() {
    let mut account = account("https://svc.test");
    let mut credential = CredentialBlob::new(BTreeMap::new());
    credential.state = Some(json!({ "access": "old" }));
    let refresh = |result| {
        let provider = provider(runtime(result));
        let (account, credential) = (account.clone(), credential.clone());
        async move {
            let cancel = CancellationToken::new();
            provider.refresh(&account, &credential, cancel).await
        }
    };
    let revoked = Ok(json!({ "needsSignIn": true, "message": "Key revoked" }));
    assert_eq!(
        refresh(revoked).await.unwrap(),
        Outcome::NeedsSignIn(Some("Key revoked".into()))
    );
    let thrown = refresh(Err("socket hang up: SECRET-DETAIL".into()));
    let thrown = thrown.await.unwrap_err();
    assert!(matches!(thrown, ProviderError::Transient(_)));
    assert!(!thrown.to_string().contains("SECRET-DETAIL"));
    let ready = Ok(json!({ "state": { "access": "new" }, "expiresAt": "2100-01-01T00:00:00Z" }));
    assert!(matches!(refresh(ready).await.unwrap(), Outcome::Ready(_)));

    account.credentials = Some(code(&["signIn", "apply"], "hash"));
    let without = provider(runtime(Ok(json!({}))));
    let outcome = without.refresh(&account, &credential, CancellationToken::new());
    assert!(matches!(outcome.await.unwrap(), Outcome::NeedsSignIn(_)));
    assert!(!without.can_refresh(&credential, &account));
}

#[test]
fn framing_headers_control_characters_and_long_identities_are_refused() {
    for headers in [
        json!({ "host": "evil.test" }),
        json!({ "Content-Length": "0" }),
        json!({ "transfer-encoding": "chunked" }),
        json!({ "x-a": "line\r\nbreak" }),
        json!({ "bad name": "x" }),
        json!({ "proxy-authorization": "x" }),
    ] {
        let refused = valid_applied(&json!({ "headers": headers })).unwrap_err();
        assert!(refused.contains("not allowed"), "{refused}");
    }
    let refused = valid_applied(&json!({ "query": { "": "x" } })).unwrap_err();
    assert!(refused.contains("not allowed"), "{refused}");
    let applied = valid_applied(&json!({ "headers": { "X-A": "1" }, "url": "u" })).unwrap();
    assert_eq!(
        applied.headers,
        BTreeMap::from([("x-a".to_owned(), "1".to_owned())])
    );
    assert!(applied.query.is_empty());

    assert_eq!(
        valid_identity(&json!({ "login": "octo", "long": "x".repeat(201),
            "ctrl": "a\u{7}b", "num": 3, "bad key": "x", "nested": { "a": 1 }, "empty": "" })),
        Some(BTreeMap::from([("login".to_owned(), "octo".to_owned())]))
    );
    assert_eq!(valid_identity(&json!("text")), None);
    assert_eq!(valid_identity(&json!({ "a": 1 })), None);
}

#[tokio::test]
async fn revoke_runs_the_codes_revoke() {
    let origin = fake_service(|hit| {
        assert_eq!((hit.path.as_str(), hit.body.as_str()), ("/revoke", "r"));
        (200, json!({}))
    })
    .await;
    let run = runtime(Ok(json!({})));
    *run.fetch.lock().unwrap() = Some(json!({ "url": format!("{origin}/revoke"),
        "method": "POST", "body": "r" }));
    let mut account = account(&origin);
    account.credentials = Some(code(&["revoke"], "hash"));
    let mut credential = CredentialBlob::new(BTreeMap::new());
    credential.state = Some(json!({ "refresh": "r" }));
    provider(run.clone()).revoke(&account, &credential).await;
    let answer = run.fetched.lock().unwrap().take().unwrap().unwrap();
    assert_eq!(answer["status"], 200);
}

/// The vault over this provider, with the code the extension has now.
struct Installed {
    code: Mutex<Arc<CredentialCode>>,
    provider: Arc<ExtensionProvider>,
}

impl Definitions for Installed {
    fn kind(&self, _: &AccountRow) -> Option<Arc<Value>> {
        Some(account("https://svc.test").kind)
    }
    fn credentials(&self, _: &AccountRow) -> Option<Arc<CredentialCode>> {
        Some(self.code.lock().unwrap().clone())
    }
    fn provider(&self, _: &Value) -> Arc<dyn CredentialProvider> {
        self.provider.clone()
    }
}

async fn installed(
    run: Arc<Runtime>,
) -> (
    tempfile::TempDir,
    CredentialVault,
    Arc<Installed>,
    ProviderAccount,
) {
    let home = tempfile::tempdir().unwrap();
    let db = Db::open(home.path().join("db.sqlite"), Arc::new(|_| {})).unwrap();
    let key = MasterKey::load_or_create(home.path()).await.unwrap();
    let row = NewAccount {
        id: "a".into(),
        kind: "svc".into(),
        name: "A".into(),
        created_at: "x".into(),
        updated_at: "x".into(),
        ..NewAccount::default()
    };
    db.call(move |session| Ok::<_, VaultError>(repository::insert(session.conn(), &row)?))
        .await
        .unwrap();
    let installed = Arc::new(Installed {
        code: Mutex::new(code(&["signIn", "apply"], &"a".repeat(64))),
        provider: Arc::new(provider(run)),
    });
    let effects = Arc::new(crate::test_support::Recorder::default());
    let clock = Arc::new(|| 1_767_225_600_000_i64);
    let vault = CredentialVault::new(db, key, installed.clone(), clock, true, effects);
    let mut account = account("https://svc.test");
    account.credentials = Some(installed.code.lock().unwrap().clone());
    (home, vault, installed, account)
}

fn hop() -> ApplyRequest {
    ApplyRequest {
        method: "GET".into(),
        url: Url::parse("https://api.test/x").unwrap(),
        headers: BTreeMap::new(),
        body: None,
        streamed: false,
    }
}

#[tokio::test]
async fn a_credential_is_not_handed_to_code_consent_no_longer_covers() {
    let run = runtime(Ok(json!({ "state": { "t": "tok" },
        "expiresAt": 4_102_444_800_000_i64 })));
    let (_home, vault, installed, mut account) = installed(run.clone()).await;
    vault.save_secrets(&account, BTreeMap::new()).await.unwrap();
    let row = vault.row("a").await.unwrap().unwrap();
    assert_eq!(row.status, AccountStatus::Ready);
    assert_eq!(row.expires_at.as_deref(), Some("2100-01-01T00:00:00.000Z"));
    *run.result.lock().unwrap() = Ok(json!({ "headers": { "authorization": "Bearer tok" } }));
    let applied = vault.apply(&account, &hop()).await.unwrap().unwrap();
    assert_eq!(applied.headers["authorization"], "Bearer tok");

    let updated = code(&["signIn", "apply"], &"b".repeat(64));
    *installed.code.lock().unwrap() = updated.clone();
    account.credentials = Some(updated);
    let state = vault.state("a").await.unwrap().state;
    assert_eq!(state, AccountState::NeedsSignIn);
    let refused = vault.apply(&account, &hop()).await.unwrap().unwrap_err();
    assert_eq!(refused.state, AccountState::NeedsSignIn);
}

#[tokio::test]
async fn a_throw_in_apply_fails_that_request_only() {
    let run = runtime(Ok(json!({ "state": {} })));
    let (_home, vault, _, account) = installed(run.clone()).await;
    vault.save_secrets(&account, BTreeMap::new()).await.unwrap();
    *run.result.lock().unwrap() = Err("boom with private key".into());
    let refused = vault.apply(&account, &hop()).await.unwrap().unwrap_err();
    assert_eq!(refused.state, AccountState::Failed);
    let row = vault.row("a").await.unwrap().unwrap();
    assert_eq!(row.status, AccountStatus::Ready);
}
