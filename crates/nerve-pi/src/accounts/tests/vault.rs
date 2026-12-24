use super::*;
use crate::accounts::provider::{Ready, StaticProvider};
use crate::accounts::repository::NewAccount;
use crate::ports::PortFuture;
use crate::test_support::Recorder;
use serde_json::{Map, json};
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};

const START: i64 = 1_767_225_600_000; // 2026-01-01T00:00:00.000Z

/// Signs in with a token that lives five minutes; refreshing answers as `next` says.
#[derive(Default)]
struct Tokens {
    refreshes: AtomicUsize,
    next: Mutex<Option<Result<Outcome, ProviderError>>>,
}

fn ready(token: &str, expires: i64) -> Outcome {
    Outcome::Ready(Ready {
        state: Some(json!({ "token": token })),
        expires_at: date::to_iso_string(expires),
        ..Ready::default()
    })
}

impl CredentialProvider for Tokens {
    fn sign_in<'a>(
        &'a self,
        _: &'a ProviderAccount,
        _: &'a BTreeMap<String, String>,
        _: Option<SignInInteraction>,
    ) -> PortFuture<'a, Result<Outcome, ProviderError>> {
        Box::pin(async { Ok(ready("first", START + 300_000)) })
    }
    fn refresh<'a>(
        &'a self,
        _: &'a ProviderAccount,
        _: &'a CredentialBlob,
        _: CancellationToken,
    ) -> PortFuture<'a, Result<Outcome, ProviderError>> {
        self.refreshes.fetch_add(1, Ordering::SeqCst);
        let next = self.next.lock().unwrap().clone();
        Box::pin(async { next.unwrap_or_else(|| Ok(ready("second", START + 3_600_000))) })
    }
    fn can_refresh(&self, _: &CredentialBlob, _: &ProviderAccount) -> bool {
        true
    }
    fn apply<'a>(
        &'a self,
        _: &'a ProviderAccount,
        credential: &'a CredentialBlob,
        _: &'a ApplyRequest,
    ) -> PortFuture<'a, Result<Applied, ProviderError>> {
        let token = credential.state.as_ref().unwrap()["token"]
            .as_str()
            .unwrap();
        let mut applied = Applied::default();
        applied.headers.insert("authorization".into(), token.into());
        Box::pin(async { Ok(applied) })
    }
}

struct Kinds {
    kind: Option<Arc<Value>>,
    provider: Arc<dyn CredentialProvider>,
}

impl Definitions for Kinds {
    fn kind(&self, _: &AccountRow) -> Option<Arc<Value>> {
        self.kind.clone()
    }
    fn provider(&self, _: &Value) -> Arc<dyn CredentialProvider> {
        self.provider.clone()
    }
}

struct Fixture {
    _home: tempfile::TempDir,
    db: Db,
    vault: CredentialVault,
    now: Arc<AtomicI64>,
    kind: Arc<Value>,
    effects: Arc<Recorder>,
}

impl Fixture {
    async fn new(kind: Value, provider: Arc<dyn CredentialProvider>) -> Fixture {
        let home = tempfile::tempdir().unwrap();
        let db = Db::open(home.path().join("db.sqlite"), Arc::new(|_| {})).unwrap();
        let key = MasterKey::load_or_create(home.path()).await.unwrap();
        let now = Arc::new(AtomicI64::new(START));
        let clock = {
            let now = now.clone();
            Arc::new(move || now.load(Ordering::SeqCst))
        };
        let kind = Arc::new(kind);
        let effects = Arc::new(Recorder::default());
        let kinds = Kinds {
            kind: Some(kind.clone()),
            provider,
        };
        let vault = CredentialVault::new(
            db.clone(),
            key,
            Arc::new(kinds),
            clock,
            true,
            effects.clone(),
        );
        Fixture {
            _home: home,
            db,
            vault,
            now,
            kind,
            effects,
        }
    }

    async fn add(&self, id: &str) -> ProviderAccount {
        let account = NewAccount {
            id: id.to_owned(),
            kind: "svc".into(),
            name: id.to_owned(),
            created_at: "now".into(),
            updated_at: "now".into(),
            ..NewAccount::default()
        };
        self.db
            .call(move |session| Ok::<_, VaultError>(repository::insert(session.conn(), &account)?))
            .await
            .unwrap();
        ProviderAccount {
            id: id.to_owned(),
            kind: self.kind.clone(),
            fields: Map::new(),
            credentials: None,
        }
    }

    async fn row(&self, id: &str) -> AccountRow {
        self.vault.row(id).await.unwrap().unwrap()
    }
}

fn request() -> ApplyRequest {
    ApplyRequest {
        method: "GET".into(),
        url: url::Url::parse("https://svc.test/a").unwrap(),
        headers: BTreeMap::new(),
        body: None,
    }
}

fn secrets(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

#[tokio::test]
async fn saving_some_secrets_keeps_the_others_and_waits_for_the_rest() {
    let kind = json!({ "kind": "svc",
        "secrets": { "keyId": { "label": "Key id" }, "keySecret": { "label": "Key secret" } },
        "auth": [{ "scheme": "header", "name": "X-Key-Id", "secret": "keyId" },
                 { "scheme": "query", "name": "sig", "secret": "keySecret" }] });
    let fixture = Fixture::new(kind, Arc::new(StaticProvider)).await;
    let account = fixture.add("a").await;
    let save = |pairs| fixture.vault.save_secrets(&account, secrets(pairs));
    save(&[("keyId", "id-1")]).await.unwrap();
    assert_eq!(fixture.row("a").await.status, AccountStatus::NeedsSignIn);
    let refused = fixture.vault.apply(&account, &request()).await.unwrap();
    assert_eq!(refused.unwrap_err().state, AccountState::NeedsSignIn);
    save(&[("keySecret", "s3")]).await.unwrap();
    let applied = fixture
        .vault
        .apply(&account, &request())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(applied.headers, secrets(&[("x-key-id", "id-1")]));
    assert_eq!(applied.query, secrets(&[("sig", "s3")]));
}

#[tokio::test]
async fn a_moved_blob_is_refused_and_use_is_recorded_once_a_minute() {
    let kind =
        json!({ "kind": "svc", "secret": { "label": "Token" }, "auth": { "scheme": "bearer" } });
    let fixture = Fixture::new(kind, Arc::new(StaticProvider)).await;
    let (a, b) = (fixture.add("a").await, fixture.add("b").await);
    let save = fixture.vault.save_secrets(&a, secrets(&[("secret", "t")]));
    save.await.unwrap();
    assert_eq!(fixture.row("a").await.last_used_at, None);
    fixture.vault.apply(&a, &request()).await.unwrap().unwrap();
    let first = fixture.row("a").await.last_used_at;
    assert_eq!(first.as_deref(), Some("2026-01-01T00:00:00.000Z"));
    fixture.now.fetch_add(30_000, Ordering::SeqCst);
    fixture.vault.apply(&a, &request()).await.unwrap().unwrap();
    assert_eq!(fixture.row("a").await.last_used_at, first);
    fixture.now.fetch_add(31_000, Ordering::SeqCst);
    fixture.vault.touch("a");
    let later = fixture.row("a").await.last_used_at;
    assert_eq!(later.as_deref(), Some("2026-01-01T00:01:01.000Z"));

    let move_blob = "UPDATE account SET status = 'ready', credential =
        (SELECT credential FROM account WHERE id = 'a') WHERE id = 'b'";
    fixture
        .db
        .call(move |session| Ok::<_, VaultError>(session.conn().execute_batch(move_blob)?))
        .await
        .unwrap();
    let refused = fixture.vault.apply(&b, &request()).await.unwrap();
    assert_eq!(
        refused.unwrap_err(),
        because(AccountState::Failed, UNREADABLE)
    );
}

#[tokio::test]
async fn refreshes_before_expiry_once_and_reuses_it_after_a_rejection() {
    let provider = Arc::new(Tokens::default());
    let fixture = Fixture::new(json!({ "kind": "svc" }), provider.clone()).await;
    let account = fixture.add("a").await;
    fixture
        .vault
        .save_secrets(&account, BTreeMap::new())
        .await
        .unwrap();
    let request = request();
    let apply = || fixture.vault.apply(&account, &request);
    assert_eq!(
        apply().await.unwrap().unwrap().headers["authorization"],
        "first"
    );
    fixture.now.store(START + 250_000, Ordering::SeqCst);
    let started = START + 250_000;
    let (one, two) = tokio::join!(apply(), apply());
    assert_eq!(one.unwrap().unwrap().headers["authorization"], "second");
    assert_eq!(two.unwrap().unwrap().headers["authorization"], "second");
    let retry = fixture.vault.refresh_after_rejection(&account, started);
    assert!(retry.await.unwrap());
    assert_eq!(provider.refreshes.load(Ordering::SeqCst), 1);
    // A refresh is not an account change.
    assert_eq!(
        fixture.effects.take(),
        [r#"credential_refreshed Account("a")"#]
    );
}

#[tokio::test]
async fn an_outage_keeps_the_credential_and_a_refusal_ends_the_sign_in() {
    let provider = Arc::new(Tokens::default());
    let fixture = Fixture::new(json!({ "kind": "svc" }), provider.clone()).await;
    let account = fixture.add("a").await;
    fixture
        .vault
        .save_secrets(&account, BTreeMap::new())
        .await
        .unwrap();
    fixture.vault.touch("a");
    let sweep = || fixture.vault.refresh_due(CancellationToken::new());
    *provider.next.lock().unwrap() = Some(Err(ProviderError::Transient("down".into())));
    assert_eq!(sweep().await.unwrap().unreachable, 1);
    assert_eq!(fixture.row("a").await.status, AccountStatus::Ready);
    *provider.next.lock().unwrap() = Some(Ok(Outcome::NeedsSignIn(None)));
    let problems = sweep().await.unwrap().problems;
    assert_eq!(problems[0].error.as_deref(), Some("Sign in again."));
    let row = fixture.row("a").await;
    assert_eq!(row.status, AccountStatus::NeedsSignIn);
    assert_eq!(row.expires_at, None);
    assert_eq!(sweep().await.unwrap().checked, 0);
}

#[tokio::test]
async fn with_refresh_off_no_provider_refreshes() {
    let provider = Arc::new(Tokens::default());
    let mut fixture = Fixture::new(json!({ "kind": "svc" }), provider.clone()).await;
    fixture.vault.oauth_refresh = false;
    let account = fixture.add("a").await;
    let save = fixture.vault.save_secrets(&account, BTreeMap::new());
    save.await.unwrap();
    fixture.vault.touch("a");
    let request = request();
    // About to expire: the token is still used.
    fixture.now.store(START + 250_000, Ordering::SeqCst);
    let applied = fixture.vault.apply(&account, &request).await.unwrap();
    assert_eq!(applied.unwrap().headers["authorization"], "first");
    let started = START + 250_000;
    let retried = fixture.vault.refresh_after_rejection(&account, started);
    assert!(!retried.await.unwrap());
    let sweep = fixture.vault.refresh_due(CancellationToken::new());
    assert_eq!(sweep.await.unwrap().checked, 0);
    fixture.now.store(START + 400_000, Ordering::SeqCst);
    let refused = fixture.vault.apply(&account, &request).await.unwrap();
    assert_eq!(
        refused.unwrap_err(),
        because(AccountState::Unreachable, REFRESH_OFF)
    );
    assert_eq!(fixture.row("a").await.status, AccountStatus::Ready);
    assert_eq!(provider.refreshes.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_refresh_is_stored_when_the_caller_gives_up() {
    let provider = Arc::new(Tokens::default());
    let fixture = Fixture::new(json!({ "kind": "svc" }), provider.clone()).await;
    let account = fixture.add("a").await;
    let save = fixture.vault.save_secrets(&account, BTreeMap::new());
    save.await.unwrap();
    fixture.now.store(START + 250_000, Ordering::SeqCst);
    // Holding the account's lock keeps the refresh from finishing while the caller waits.
    let held = fixture.vault.lock("a").await;
    let request = request();
    let apply = fixture.vault.apply(&account, &request);
    let given_up = tokio::time::timeout(std::time::Duration::from_millis(100), apply).await;
    assert!(given_up.is_err());
    drop(held);
    drop(fixture.vault.lock("a").await);
    assert_eq!(provider.refreshes.load(Ordering::SeqCst), 1);
}
