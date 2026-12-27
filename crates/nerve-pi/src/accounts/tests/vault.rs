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
        streamed: false,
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

/// The scripted refreshing provider of `credential-vault.test.ts`: the state is
/// `{ access, refresh? }`, `refresh` answers from `outcomes`, then repeats `then`.
#[derive(Default)]
struct Scripted {
    required: Vec<String>,
    outcomes: Mutex<std::collections::VecDeque<Result<Outcome, ProviderError>>>,
    then: Option<Result<Outcome, ProviderError>>,
    calls: Mutex<Vec<String>>,
}

impl Scripted {
    fn answering(then: Result<Outcome, ProviderError>) -> Arc<Scripted> {
        Arc::new(Scripted {
            then: Some(then),
            ..Scripted::default()
        })
    }

    fn calls(&self) -> usize {
        self.calls.lock().unwrap().len()
    }
}

impl CredentialProvider for Scripted {
    fn sign_in<'a>(
        &'a self,
        _: &'a ProviderAccount,
        _: &'a BTreeMap<String, String>,
        _: Option<SignInInteraction>,
    ) -> PortFuture<'a, Result<Outcome, ProviderError>> {
        Box::pin(async { Ok(Outcome::Ready(Ready::default())) })
    }
    fn interactive(&self) -> bool {
        true
    }
    fn refresh<'a>(
        &'a self,
        _: &'a ProviderAccount,
        credential: &'a CredentialBlob,
        _: CancellationToken,
    ) -> PortFuture<'a, Result<Outcome, ProviderError>> {
        let state = credential.state.as_ref().unwrap();
        let refresh = state["refresh"].as_str().unwrap_or_default();
        self.calls.lock().unwrap().push(refresh.to_owned());
        let next = self.outcomes.lock().unwrap().pop_front();
        let next = next.or_else(|| self.then.clone()).unwrap();
        // Long enough that concurrent callers are waiting on the account.
        Box::pin(async {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            next
        })
    }
    fn can_refresh(&self, credential: &CredentialBlob, _: &ProviderAccount) -> bool {
        let state = credential.state.as_ref();
        state.is_some_and(|state| state["refresh"].is_string())
    }
    fn required_scopes(&self, _: &ProviderAccount) -> Vec<String> {
        self.required.clone()
    }
    fn apply<'a>(
        &'a self,
        _: &'a ProviderAccount,
        credential: &'a CredentialBlob,
        _: &'a ApplyRequest,
    ) -> PortFuture<'a, Result<Applied, ProviderError>> {
        let state = credential.state.as_ref().unwrap();
        let token = format!("Bearer {}", state["access"].as_str().unwrap());
        let mut applied = Applied::default();
        applied.headers.insert("authorization".into(), token);
        Box::pin(async { Ok(applied) })
    }
}

fn fresh(access: &str, refresh: Option<&str>) -> Ready {
    let mut state = json!({ "access": access });
    if let Some(refresh) = refresh {
        state["refresh"] = refresh.into();
    }
    Ready {
        state: Some(state),
        expires_at: Some("2026-01-01T01:00:00.000Z".into()),
        ..Ready::default()
    }
}

struct Seed {
    state: Value,
    expires_in: Option<i64>,
    used_ago: Option<i64>,
    status: AccountStatus,
    granted: Option<&'static [&'static str]>,
}

impl Default for Seed {
    fn default() -> Seed {
        Seed {
            state: json!({ "access": "old", "refresh": "r-old" }),
            expires_in: Some(30_000),
            used_ago: Some(1000),
            status: AccountStatus::Ready,
            granted: None,
        }
    }
}

fn expiring(millis: i64) -> Seed {
    Seed {
        expires_in: Some(millis),
        ..Seed::default()
    }
}

impl Fixture {
    async fn scripted(provider: Arc<Scripted>) -> Fixture {
        Fixture::new(json!({ "kind": "svc" }), provider).await
    }

    async fn seed(&self, id: &str, seed: Seed) -> ProviderAccount {
        let account = self.add(id).await;
        let mut blob = CredentialBlob::new(BTreeMap::new());
        blob.state = Some(seed.state);
        blob.granted_scopes = seed
            .granted
            .map(|scopes| scopes.iter().map(|scope| (*scope).to_owned()).collect());
        let now = self.now.load(Ordering::SeqCst);
        let expires = seed.expires_in.and_then(|ms| date::to_iso_string(now + ms));
        self.vault
            .write_blob(id, Some(&blob), seed.status, expires)
            .await
            .unwrap();
        if let Some(ago) = seed.used_ago {
            let (id, at) = (id.to_owned(), date::to_iso_string(now - ago).unwrap());
            self.db
                .call(move |session| {
                    Ok::<_, VaultError>(repository::touch(session.conn(), &id, &at)?)
                })
                .await
                .unwrap();
        }
        account
    }

    async fn blob(&self, id: &str) -> CredentialBlob {
        self.vault.open(id).await.unwrap().unwrap()
    }

    async fn bearer(&self, account: &ProviderAccount) -> Result<String, VaultState> {
        let applied = self.vault.apply(account, &request()).await.unwrap();
        applied.map(|applied| applied.headers["authorization"].clone())
    }
}

#[tokio::test]
async fn a_token_expiring_within_a_minute_is_stored_before_it_is_used() {
    let provider = Scripted::answering(Ok(Outcome::Ready(fresh("new", Some("r-new")))));
    let fixture = Fixture::scripted(provider.clone()).await;
    let account = fixture.seed("a", expiring(30_000)).await;
    assert_eq!(fixture.bearer(&account).await.unwrap(), "Bearer new");
    assert_eq!(fixture.blob("a").await.state.unwrap()["access"], "new");
    let row = fixture.row("a").await;
    assert_eq!(row.expires_at.as_deref(), Some("2026-01-01T01:00:00.000Z"));
    assert_eq!(row.status, AccountStatus::Ready);
    fixture.bearer(&account).await.unwrap();
    assert_eq!(provider.calls(), 1);

    let later = fixture.seed("b", expiring(5 * 60_000)).await;
    assert_eq!(fixture.bearer(&later).await.unwrap(), "Bearer old");
    assert_eq!(provider.calls(), 1);
}

#[tokio::test]
async fn concurrent_requests_share_one_refresh_and_keep_a_returned_old_token() {
    let provider = Scripted::answering(Ok(Outcome::Ready(fresh("new", Some("r-old")))));
    let fixture = Fixture::scripted(provider.clone()).await;
    let account = fixture.seed("a", Seed::default()).await;
    let all = tokio::join!(
        fixture.bearer(&account),
        fixture.bearer(&account),
        fixture.bearer(&account)
    );
    for result in [all.0, all.1, all.2] {
        assert_eq!(result.unwrap(), "Bearer new");
    }
    assert_eq!(provider.calls(), 1);
    assert_eq!(
        fixture.blob("a").await.state,
        Some(json!({ "access": "new", "refresh": "r-old" }))
    );
}

#[tokio::test]
async fn a_refused_refresh_is_stored_and_the_old_token_is_not_used() {
    for (outcome, status, expected, message) in [
        (
            Outcome::NeedsSignIn(Some("Sign in again.".into())),
            AccountStatus::NeedsSignIn,
            AccountState::NeedsSignIn,
            "Sign in again.",
        ),
        (
            Outcome::Failed(Some("Check the client secret.".into())),
            AccountStatus::Failed,
            AccountState::Failed,
            "Check the client secret.",
        ),
    ] {
        let fixture = Fixture::scripted(Scripted::answering(Ok(outcome))).await;
        let account = fixture.seed("a", Seed::default()).await;
        let refused = fixture.bearer(&account).await.unwrap_err();
        assert_eq!(refused, because(expected, message));
        assert_eq!(fixture.row("a").await.status, status);
        assert_eq!(fixture.vault.state("a").await.unwrap().state, expected);
    }
}

#[tokio::test]
async fn a_transient_failure_leaves_the_row_and_the_request_is_unreachable() {
    let down = Err(ProviderError::Transient("down".into()));
    let fixture = Fixture::scripted(Scripted::answering(down)).await;
    let account = fixture.seed("a", Seed::default()).await;
    let before = fixture.row("a").await;
    let refused = fixture.bearer(&account).await.unwrap_err();
    assert_eq!(refused, because(AccountState::Unreachable, "down"));
    assert_eq!(fixture.row("a").await, before);
}

#[tokio::test]
async fn fewer_granted_scopes_than_needed_need_sign_in() {
    let mut narrowed = fresh("new", Some("r"));
    narrowed.granted_scopes = Some(vec!["read".into()]);
    let provider = Arc::new(Scripted {
        required: vec!["read".into(), "write".into()],
        then: Some(Ok(Outcome::Ready(narrowed))),
        ..Scripted::default()
    });
    let fixture = Fixture::scripted(provider).await;
    let granted = |scopes, millis| Seed {
        granted: Some(scopes),
        ..expiring(millis)
    };
    let lacking = fixture.seed("lacking", granted(&["read"], 300_000)).await;
    let state = fixture.vault.state("lacking").await.unwrap().state;
    assert_eq!(state, AccountState::NeedsSignIn);
    assert!(fixture.bearer(&lacking).await.is_err());
    fixture
        .seed("enough", granted(&["read", "write"], 300_000))
        .await;
    let state = fixture.vault.state("enough").await.unwrap().state;
    assert_eq!(state, AccountState::Ready);
    let narrowed = fixture
        .seed("narrowed", granted(&["read", "write"], 10_000))
        .await;
    let refused = fixture.bearer(&narrowed).await.unwrap_err();
    assert_eq!(refused.state, AccountState::NeedsSignIn);
    let status = fixture.row("narrowed").await.status;
    assert_eq!(status, AccountStatus::NeedsSignIn);
}

#[tokio::test]
async fn availability_never_refreshes() {
    let provider = Scripted::answering(Ok(Outcome::Ready(fresh("new", None))));
    let fixture = Fixture::scripted(provider.clone()).await;
    fixture.seed("with", expiring(-60_000)).await;
    let without = Seed {
        state: json!({ "access": "a" }),
        ..expiring(-60_000)
    };
    let without = fixture.seed("without", without).await;
    let state = fixture.vault.state("with").await.unwrap().state;
    assert_eq!(state, AccountState::Ready);
    let state = fixture.vault.state("without").await.unwrap().state;
    assert_eq!(state, AccountState::NeedsSignIn);
    assert_eq!(provider.calls(), 0);
    let refused = fixture.bearer(&without).await.unwrap_err();
    assert_eq!(refused.state, AccountState::NeedsSignIn);
}

#[tokio::test]
async fn after_a_401_only_requests_begun_after_the_last_refresh_refresh_again() {
    let provider = Scripted::answering(Ok(Outcome::Ready(fresh("new", Some("r-new")))));
    let fixture = Fixture::scripted(provider.clone()).await;
    let account = fixture.seed("a", expiring(5 * 60_000)).await;
    let rejected = |began| fixture.vault.refresh_after_rejection(&account, began);
    assert!(rejected(START).await.unwrap());
    assert!(rejected(START).await.unwrap());
    assert_eq!(provider.calls(), 1);
    fixture.now.fetch_add(10_000, Ordering::SeqCst);
    assert!(rejected(START + 10_000).await.unwrap());
    assert_eq!(provider.calls(), 2);

    // Typed-in secrets have nothing to refresh.
    let kind = json!({ "kind": "svc", "secret": { "label": "Token" } });
    let typed = Fixture::new(kind, Arc::new(StaticProvider)).await;
    let account = typed.add("t").await;
    let retried = typed.vault.refresh_after_rejection(&account, 0);
    assert!(!retried.await.unwrap());
}

#[tokio::test]
async fn the_sweep_takes_accounts_about_to_expire_and_recently_used() {
    let provider = Scripted::answering(Ok(Outcome::Ready(fresh("new", Some("r-new")))));
    let fixture = Fixture::scripted(provider.clone()).await;
    fixture.seed("due", expiring(5 * 60_000)).await;
    fixture.seed("later", expiring(20 * 60_000)).await;
    let used = |used_ago| Seed {
        used_ago,
        ..expiring(5 * 60_000)
    };
    fixture.seed("stale", used(Some(31 * 86_400_000))).await;
    fixture.seed("unused", used(None)).await;
    let broken = Seed {
        status: AccountStatus::Failed,
        ..expiring(5 * 60_000)
    };
    fixture.seed("broken", broken).await;
    let forever = Seed {
        expires_in: None,
        ..Seed::default()
    };
    fixture.seed("forever", forever).await;
    let no_token = Seed {
        state: json!({ "access": "a" }),
        ..expiring(5 * 60_000)
    };
    fixture.seed("no-token", no_token).await;
    let sweep = fixture.vault.refresh_due(CancellationToken::new()).await;
    let expected = RefreshSweep {
        checked: 2,
        refreshed: 1,
        skipped: 1,
        ..RefreshSweep::default()
    };
    assert_eq!(sweep.unwrap(), expected);
    assert_eq!(provider.calls(), 1);
    assert_eq!(fixture.blob("due").await.state.unwrap()["access"], "new");
    assert_eq!(fixture.blob("later").await.state.unwrap()["access"], "old");
}

#[tokio::test]
async fn the_sweep_reports_what_needs_the_user_without_recording_use() {
    let outcomes = [
        Ok(Outcome::NeedsSignIn(Some("Revoked.".into()))),
        Ok(Outcome::Failed(Some("Bad client.".into()))),
        Ok(Outcome::Ready(fresh("ok", Some("r")))),
    ];
    let provider = Arc::new(Scripted {
        outcomes: Mutex::new(outcomes.into()),
        ..Scripted::default()
    });
    let fixture = Fixture::scripted(provider).await;
    fixture.seed("one", expiring(60_000)).await;
    fixture.seed("two", expiring(120_000)).await;
    fixture.seed("three", expiring(180_000)).await;
    let last_used = fixture.row("one").await.last_used_at;
    let sweep = fixture.vault.refresh_due(CancellationToken::new()).await;
    let sweep = sweep.unwrap();
    let problem = |id: &str, state, error: &str| RefreshProblem {
        id: id.into(),
        kind: "svc".into(),
        name: id.into(),
        state,
        error: Some(error.into()),
    };
    assert_eq!(
        sweep.problems,
        [
            problem("one", AccountState::NeedsSignIn, "Revoked."),
            problem("two", AccountState::Failed, "Bad client."),
        ]
    );
    assert_eq!(sweep.refreshed, 1);
    assert_eq!(fixture.row("one").await.last_used_at, last_used);
    let again = fixture.vault.refresh_due(CancellationToken::new()).await;
    assert_eq!(again.unwrap().checked, 0);
}

#[tokio::test]
async fn the_sweep_counts_outages_and_stops_when_cancelled() {
    let down = Err(ProviderError::Transient("down".into()));
    let provider = Scripted::answering(down);
    let fixture = Fixture::scripted(provider.clone()).await;
    fixture.seed("a", expiring(60_000)).await;
    fixture.seed("b", expiring(90_000)).await;
    let sweep = fixture.vault.refresh_due(CancellationToken::new()).await;
    let sweep = sweep.unwrap();
    assert_eq!((sweep.unreachable, sweep.problems.len()), (2, 0));
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    let aborted = fixture.vault.refresh_due(cancelled).await.unwrap();
    assert_eq!(aborted.unreachable, 0);
    assert_eq!(provider.calls(), 2);
}

#[tokio::test]
async fn an_account_without_a_definition_is_unavailable() {
    let kind = json!({ "kind": "svc", "secret": { "label": "Token" } });
    let mut fixture = Fixture::new(kind, Arc::new(StaticProvider)).await;
    let account = fixture.add("a").await;
    let state = |state: VaultState| state.state;
    let before = fixture.vault.state("a").await.unwrap();
    assert_eq!(state(before), AccountState::NeedsSignIn);
    let save = fixture
        .vault
        .save_secrets(&account, secrets(&[("secret", "t")]));
    save.await.unwrap();
    let saved = fixture.vault.state("a").await.unwrap();
    assert_eq!(state(saved), AccountState::Ready);
    let gone = Kinds {
        kind: None,
        provider: Arc::new(StaticProvider),
    };
    let key = MasterKey::load(fixture._home.path()).await.unwrap();
    let clock: Clock = Arc::new(|| START);
    let effects = fixture.effects.clone();
    fixture.vault = CredentialVault::new(
        fixture.db.clone(),
        key,
        Arc::new(gone),
        clock,
        true,
        effects,
    );
    let gone = fixture.vault.state("a").await.unwrap();
    assert_eq!(state(gone), AccountState::Unavailable);
    let refused = fixture.vault.apply(&account, &request()).await.unwrap();
    assert_eq!(refused.unwrap_err().state, AccountState::Unavailable);
}

#[tokio::test]
async fn one_account_does_not_wait_for_another() {
    let kind = json!({ "kind": "svc" });
    let fixture = Fixture::new(kind, Arc::new(StaticProvider)).await;
    let held = fixture.vault.lock("a").await;
    let same = fixture.vault.lock("a");
    let waiting = tokio::time::timeout(std::time::Duration::from_millis(50), same);
    assert!(waiting.await.is_err());
    drop(fixture.vault.lock("b").await);
    drop(held);
    drop(fixture.vault.lock("a").await);
}

struct Says;

impl CredentialProvider for Says {
    fn sign_in<'a>(
        &'a self,
        _: &'a ProviderAccount,
        _: &'a BTreeMap<String, String>,
        _: Option<SignInInteraction>,
    ) -> PortFuture<'a, Result<Outcome, ProviderError>> {
        Box::pin(async { Err(ProviderError::Other("The service said no".into())) })
    }
    fn refresh<'a>(
        &'a self,
        _: &'a ProviderAccount,
        _: &'a CredentialBlob,
        _: CancellationToken,
    ) -> PortFuture<'a, Result<Outcome, ProviderError>> {
        unreachable!("nothing refreshes")
    }
    fn apply<'a>(
        &'a self,
        _: &'a ProviderAccount,
        _: &'a CredentialBlob,
        _: &'a ApplyRequest,
    ) -> PortFuture<'a, Result<Applied, ProviderError>> {
        unreachable!("nothing applies")
    }
}

#[tokio::test]
async fn a_provider_failure_when_saving_secrets_is_stored_as_failed() {
    let fixture = Fixture::new(json!({ "kind": "svc" }), Arc::new(Says)).await;
    let account = fixture.add("a").await;
    let save = fixture
        .vault
        .save_secrets(&account, secrets(&[("secret", "t")]));
    save.await.unwrap();
    let state = fixture.vault.state("a").await.unwrap();
    assert_eq!(state, because(AccountState::Failed, "The service said no"));
}

/// The `static provider` cases.
#[tokio::test]
async fn static_secrets_go_where_the_kind_says() {
    let apply = |kind: Value, values: &[(&str, &str)], fields: Value| {
        let account = ProviderAccount {
            id: "a".into(),
            kind: Arc::new(kind),
            fields: fields.as_object().unwrap().clone(),
            credentials: None,
        };
        let blob = CredentialBlob::new(secrets(values));
        async move {
            let applied = StaticProvider.apply(&account, &blob, &request()).await;
            applied.map(|applied| (applied.headers, applied.query))
        }
    };
    let kind = |auth: Value| json!({ "kind": "svc", "secret": { "label": "Token" }, "auth": auth });
    let bearer = kind(json!({ "scheme": "bearer" }));
    let t: &[(&str, &str)] = &[("secret", "t")];
    let headers = |pairs: &[(&str, &str)]| (secrets(pairs), BTreeMap::new());
    assert_eq!(
        apply(bearer.clone(), t, json!({})).await.unwrap(),
        headers(&[("authorization", "Bearer t")])
    );
    let header = kind(json!({ "scheme": "header", "name": "X-Api-Key" }));
    assert_eq!(
        apply(header, t, json!({})).await.unwrap(),
        headers(&[("x-api-key", "t")])
    );
    let basic = kind(json!({ "scheme": "basic", "user": "email" }));
    // base64 of `a@b.c:pw`
    assert_eq!(
        apply(basic, &[("secret", "pw")], json!({ "email": "a@b.c" }))
            .await
            .unwrap(),
        headers(&[("authorization", "Basic YUBiLmM6cHc=")])
    );
    let query = kind(json!({ "scheme": "query", "name": "api_key" }));
    assert_eq!(
        apply(query.clone(), &[("secret", "a b&c")], json!({}))
            .await
            .unwrap(),
        (BTreeMap::new(), secrets(&[("api_key", "a b&c")]))
    );

    let several = json!({ "kind": "svc",
        "secrets": { "user": { "label": "User" }, "token": { "label": "Token" } },
        "auth": [{ "scheme": "basic", "user": "ignored", "secret": "token" },
                 { "scheme": "header", "name": "X-User", "secret": "user" },
                 { "scheme": "query", "name": "u", "secret": "user" }] });
    let values: &[(&str, &str)] = &[("user", "bob"), ("token", "t")];
    // base64 of `:t`
    assert_eq!(
        apply(several, values, json!({})).await.unwrap(),
        (
            secrets(&[("authorization", "Basic OnQ="), ("x-user", "bob")]),
            secrets(&[("u", "bob")])
        )
    );

    let missing = apply(bearer.clone(), &[], json!({})).await.unwrap_err();
    assert!(
        missing.to_string().contains("secret is missing"),
        "{missing}"
    );
    let broken: &[(&str, &str)] = &[("secret", "a\nb")];
    let refused = apply(bearer, broken, json!({})).await.unwrap_err();
    assert!(
        refused.to_string().contains("not valid in a header"),
        "{refused}"
    );
    apply(query, broken, json!({})).await.unwrap();
}

#[tokio::test]
async fn a_static_sign_in_needs_every_declared_secret() {
    let account = ProviderAccount {
        id: "a".into(),
        kind: Arc::new(json!({ "kind": "svc",
            "secrets": { "a": { "label": "A" }, "b": { "label": "B" } } })),
        fields: Map::new(),
        credentials: None,
    };
    let one = secrets(&[("a", "1")]);
    let outcome = StaticProvider.sign_in(&account, &one, None).await.unwrap();
    assert_eq!(outcome, Outcome::NeedsSignIn(Some("Enter the B.".into())));
    let both = secrets(&[("a", "1"), ("b", "2")]);
    let outcome = StaticProvider.sign_in(&account, &both, None).await.unwrap();
    assert_eq!(outcome, Outcome::Ready(Ready::default()));
}
