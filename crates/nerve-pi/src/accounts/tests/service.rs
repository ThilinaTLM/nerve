use super::*;
use crate::accounts::blob::{CredentialBlob, seal_credential};
use crate::accounts::health::{AccountTests, IntegrationHealth, TestResult};
use crate::accounts::provider::ProviderError;
use crate::accounts::provider::{Outcome, Ready};
use crate::accounts::refresh::{self, JobNotices};
use crate::accounts::repository::{AccountStatus, NewAccount};
use crate::accounts::uses::PlatformUseInputs;
use crate::test_support::Recorder;
use serde_json::json;
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};
use tokio_util::sync::CancellationToken;

const START: i64 = 1_767_225_600_000; // 2026-01-01T00:00:00.000Z

struct Host(Vec<AccountDefinition>);

impl AccountHost for Host {
    fn definitions(&self) -> Vec<AccountDefinition> {
        self.0.clone()
    }
    fn project_exists<'a>(&'a self, project_id: &'a str) -> PortFuture<'a, bool> {
        Box::pin(async move { project_id.starts_with("proj") })
    }
    fn validate_field(&self, field: &Value, value: &Value) -> Result<Value, String> {
        match (field["type"].as_str(), value.as_str()) {
            (Some("string"), Some(text)) => Ok(text.trim().into()),
            _ => Err("Expected text.".into()),
        }
    }
}

fn definition(kind: Value, project_id: Option<&str>) -> AccountDefinition {
    AccountDefinition {
        kind: Arc::new(kind),
        project_id: project_id.map(str::to_owned),
        credentials: None,
    }
}

fn token_kind() -> Value {
    json!({ "kind": "svc", "label": "Service account", "test": true, "platform": "svc",
        "fields": { "name": { "type": "string" }, "siteUrl": { "type": "string", "format": "url", "label": "Site" } },
        "secret": { "label": "Token" }, "auth": { "scheme": "bearer" } })
}

struct Fixture {
    _home: tempfile::TempDir,
    accounts: Arc<AccountsService>,
    now: Arc<AtomicI64>,
}

async fn fixture() -> Fixture {
    let home = tempfile::tempdir().unwrap();
    let db = Db::open(home.path().join("db.sqlite"), Arc::new(|_| {})).unwrap();
    let key = MasterKey::load_or_create(home.path()).await.unwrap();
    let now = Arc::new(AtomicI64::new(START));
    let clock: Clock = {
        let now = now.clone();
        Arc::new(move || now.load(Ordering::SeqCst))
    };
    let host = Host(vec![
        definition(token_kind(), None),
        definition(
            json!({ "kind": "local", "label": "Local account", "fields": {} }),
            Some("proj-a"),
        ),
    ]);
    let providers = Providers {
        oauth2: Arc::new(StaticProvider),
        extension: Arc::new(StaticProvider),
    };
    let project = "INSERT INTO project VALUES ('proj-a', 'a', '/a', 'now', 'now')";
    db.call(move |session| Ok::<_, VaultError>(session.conn().execute_batch(project)?))
        .await
        .unwrap();
    let accounts = AccountsService::new(AccountsDeps {
        db,
        key,
        host: Arc::new(host),
        providers,
        uses: None,
        clock,
        oauth_refresh: true,
        effects: Arc::new(Recorder::default()),
    })
    .unwrap();
    Fixture {
        _home: home,
        accounts: Arc::new(accounts),
        now,
    }
}

fn save(kind: &str, name: &str, project: Option<&str>) -> SaveAccount {
    SaveAccount {
        kind: kind.into(),
        name: name.into(),
        project_id: project.map(str::to_owned),
        ..SaveAccount::default()
    }
}

fn secret(value: &str) -> BTreeMap<String, String> {
    BTreeMap::from([("secret".to_owned(), value.to_owned())])
}

fn code(error: AccountError) -> (&'static str, String) {
    match error {
        AccountError::Rejected { code, message, .. } => (code, message),
        AccountError::Vault(error) => ("vault", error.to_string()),
    }
}

#[tokio::test]
async fn input_and_levels_are_checked() {
    let Fixture { accounts, .. } = &fixture().await;
    let mut input = save("svc", "  Work  ", None);
    input.fields = json!({ "siteUrl": " https://svc.test// " })
        .as_object()
        .unwrap()
        .clone();
    let saved = accounts.save(input.clone()).await.unwrap();
    assert_eq!((saved.name.as_str(), saved.level), ("Work", "user"));
    assert_eq!(saved.fields["siteUrl"], "https://svc.test");
    input.fields.insert("name".into(), "x".into());
    assert_eq!(
        code(accounts.save(input).await.unwrap_err()),
        (
            "ACCOUNT_INVALID",
            "Service account has no field 'name'.".into()
        )
    );
    let refused = accounts.save(save("local", "L", None)).await.unwrap_err();
    assert_eq!(code(refused).0, "ACCOUNT_LEVEL_NOT_ALLOWED");
    let missing = accounts.save(save("svc", "x", Some("gone"))).await;
    assert_eq!(code(missing.unwrap_err()).0, "PROJECT_NOT_FOUND");
}

#[tokio::test]
async fn a_scope_sees_its_accounts_and_a_copy_keeps_the_credential() {
    let Fixture { accounts, .. } = &fixture().await;
    let user = accounts.save(save("svc", "User", None)).await.unwrap();
    accounts
        .set_secrets("svc", &user.id, secret("t"))
        .await
        .unwrap();
    let copy = accounts
        .duplicate("svc", &user.id, Some("proj-a"), None)
        .await
        .unwrap();
    assert_eq!(copy.name, "User (copy)");
    let project = accounts.reader(Some("proj-a"));
    assert_eq!(project.list("svc").await.unwrap().len(), 2);
    assert_eq!(accounts.reader(None).list("svc").await.unwrap().len(), 1);
    assert_eq!(project.get("svc", &copy.id, true).await.unwrap(), None);
    assert_eq!(
        project.state("svc", &copy.id).await.unwrap(),
        AccountState::Ready
    );
    let other = accounts.reader(Some("proj-b"));
    assert_eq!(
        other.state("svc", &copy.id).await.unwrap(),
        AccountState::NeedsSignIn
    );
    let views = accounts.views(Some("proj-a")).await.unwrap();
    assert!(views.iter().all(|view| view.state == "ready"));
    accounts.move_to("svc", &copy.id, None).await.unwrap();
    assert_eq!(accounts.reader(None).list("svc").await.unwrap().len(), 2);
    assert!(accounts.delete("svc", &copy.id).await.unwrap());
    assert!(!accounts.delete("svc", &copy.id).await.unwrap());
}

#[derive(Default)]
struct Tests(Mutex<Vec<String>>);

impl AccountTests for Tests {
    fn test<'a>(
        &'a self,
        _: &'a AccountRecord,
    ) -> PortFuture<'a, Result<TestResult, AccountError>> {
        Box::pin(async {
            Ok(TestResult {
                status: "ok".into(),
                message: None,
            })
        })
    }
    fn publish<'a>(&'a self, _: &'a str, account_id: &'a str) -> PortFuture<'a, ()> {
        self.0.lock().unwrap().push(account_id.into());
        Box::pin(async {})
    }
}

#[tokio::test]
async fn a_health_result_lasts_while_the_account_is_unchanged() {
    let fixture = fixture().await;
    let accounts = &fixture.accounts;
    let account = accounts.save(save("svc", "A", None)).await.unwrap();
    let now = fixture.now.clone();
    let clock: Clock = Arc::new(move || now.load(Ordering::SeqCst));
    let health = IntegrationHealth::new(accounts.clone(), Arc::new(Tests::default()), clock);
    let early = health.check("svc", &account.id).await.unwrap_err();
    assert_eq!(code(early).0, "ACCOUNT_NOT_READY");
    accounts
        .set_secrets("svc", &account.id, secret("t"))
        .await
        .unwrap();
    let result = health.check("svc", &account.id).await.unwrap();
    assert_eq!(result["checkedAt"], "2026-01-01T00:00:00.000Z");
    assert_eq!(health.list().await.unwrap(), vec![result]);
    let renamed = SaveAccount {
        id: Some(account.id.clone()),
        ..save("svc", "B", None)
    };
    accounts.save(renamed).await.unwrap();
    assert!(health.list().await.unwrap().is_empty());
}

struct Silent;

impl JobNotices for Silent {
    fn report(&self, _: &str, _: &str, _: &str, _: &str, _: &str) {}
    fn clear(&self, _: &str, _: &str) {}
}

#[tokio::test]
async fn an_idle_sweep_says_so() {
    let Fixture { accounts, .. } = &fixture().await;
    let client = Recorder::default();
    let summary = refresh::run(accounts, &Silent, &client, CancellationToken::new()).await;
    assert_eq!(summary.unwrap(), "Nothing to refresh.");
}

struct Inputs;

impl PlatformUseInputs for Inputs {
    fn uses(&self) -> Vec<Value> {
        vec![
            json!({ "extensionId": "on", "platform": "svc", "scopes": ["b", "a"] }),
            json!({ "extensionId": "off", "platform": "svc", "scopes": ["c"] }),
        ]
    }
    fn enabled<'a>(
        &'a self,
        _: Option<&'a str>,
    ) -> PortFuture<'a, Result<HashSet<String>, String>> {
        Box::pin(async { Ok(HashSet::from(["on".to_owned()])) })
    }
    fn levels(&self) -> PortFuture<'_, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }
}

#[tokio::test]
async fn enabled_extensions_widen_the_scopes() {
    let uses = PlatformUses::new(Arc::new(Inputs), Arc::new(|| START));
    uses.refresh().await.unwrap();
    let kind = Arc::new(json!({ "platform": "svc",
        "provider": { "type": "oauth2", "scopes": ["a"] } }));
    let widened = with_scope_union(&kind, &uses.uses_for(None));
    assert_eq!(widened["provider"]["scopes"], json!(["a", "b"]));
    assert!(uses.uses_for(Some("proj-a")).is_empty());
}

/// Cases of `accounts.service.test.ts`, `platforms.test.ts` and
/// `credential-refresh-job.test.ts`.
#[derive(Default)]
struct World {
    definitions: Mutex<Vec<AccountDefinition>>,
    /// Extensions enabled at user scope (`""`) or in a project.
    enabled: Mutex<HashMap<String, Vec<&'static str>>>,
    /// What the next refreshes answer.
    refreshes: Mutex<VecDeque<Result<Outcome, ProviderError>>>,
}

struct Scripted(Arc<World>);

impl AccountHost for Scripted {
    fn definitions(&self) -> Vec<AccountDefinition> {
        self.0.definitions.lock().unwrap().clone()
    }
    fn project_exists<'a>(&'a self, project_id: &'a str) -> PortFuture<'a, bool> {
        Box::pin(async move { matches!(project_id, "p1" | "p2") })
    }
    fn validate_field(&self, _: &Value, value: &Value) -> Result<Value, String> {
        Ok(value.clone())
    }
    fn extension_of_kind(&self, kind: &str) -> Option<String> {
        (kind == "github-device").then(|| "GitHub".to_owned())
    }
}

impl PlatformUseInputs for Scripted {
    fn uses(&self) -> Vec<Value> {
        vec![
            json!({ "extensionId": "csv-sync", "platform": "github", "scopes": ["repo"] }),
            json!({ "extensionId": "other", "platform": "jira", "scopes": ["write"] }),
        ]
    }
    fn enabled<'a>(
        &'a self,
        project_id: Option<&'a str>,
    ) -> PortFuture<'a, Result<HashSet<String>, String>> {
        let enabled = self.0.enabled.lock().unwrap();
        let ids = enabled.get(project_id.unwrap_or_default());
        let ids = ids.into_iter().flatten().map(|id| (*id).to_owned());
        let ids = ids.collect();
        Box::pin(async { Ok(ids) })
    }
    fn levels(&self) -> PortFuture<'_, Result<Vec<String>, String>> {
        Box::pin(async { Ok(vec!["p1".to_owned()]) })
    }
}

/// A provider with a refresh token that applies `state.access` as a bearer token.
struct Signed(Arc<World>);

impl CredentialProvider for Signed {
    fn sign_in<'a>(
        &'a self,
        _: &'a ProviderAccount,
        _: &'a BTreeMap<String, String>,
        _: Option<SignInInteraction>,
    ) -> PortFuture<'a, Result<Outcome, ProviderError>> {
        Box::pin(async { Ok(Outcome::NeedsSignIn(None)) })
    }
    fn interactive(&self) -> bool {
        true
    }
    fn refresh<'a>(
        &'a self,
        _: &'a ProviderAccount,
        _: &'a CredentialBlob,
        _: CancellationToken,
    ) -> PortFuture<'a, Result<Outcome, ProviderError>> {
        let next = self.0.refreshes.lock().unwrap().pop_front();
        Box::pin(async { next.expect("a scripted refresh") })
    }
    fn can_refresh(&self, _: &CredentialBlob, _: &ProviderAccount) -> bool {
        true
    }
    fn required_scopes(&self, account: &ProviderAccount) -> Vec<String> {
        let scopes = account.kind["provider"]["scopes"].as_array();
        let scopes = scopes.into_iter().flatten();
        scopes
            .filter_map(|scope| scope.as_str().map(str::to_owned))
            .collect()
    }
    fn apply<'a>(
        &'a self,
        _: &'a ProviderAccount,
        _: &'a CredentialBlob,
        _: &'a ApplyRequest,
    ) -> PortFuture<'a, Result<Applied, ProviderError>> {
        Box::pin(async { Ok(Applied::default()) })
    }
}

struct Scene {
    home: tempfile::TempDir,
    db: Db,
    accounts: Arc<AccountsService>,
    world: Arc<World>,
    effects: Arc<Recorder>,
}

async fn scene(definitions: Vec<AccountDefinition>) -> Scene {
    let home = tempfile::tempdir().unwrap();
    let db = Db::open(home.path().join("db.sqlite"), Arc::new(|_| {})).unwrap();
    let key = MasterKey::load_or_create(home.path()).await.unwrap();
    let world = Arc::new(World::default());
    *world.definitions.lock().unwrap() = definitions;
    let projects = "INSERT INTO project VALUES ('p1', 'p1', '/p1', 'now', 'now');
        INSERT INTO project VALUES ('p2', 'p2', '/p2', 'now', 'now')";
    db.call(move |session| Ok::<_, VaultError>(session.conn().execute_batch(projects)?))
        .await
        .unwrap();
    // A second apart, so that each read of the uses is new.
    let now = Arc::new(AtomicI64::new(START));
    let clock: Clock = Arc::new(move || now.fetch_add(1001, Ordering::SeqCst));
    let effects = Arc::new(Recorder::default());
    let uses = PlatformUses::new(Arc::new(Scripted(world.clone())), clock.clone());
    let accounts = AccountsService::new(AccountsDeps {
        db: db.clone(),
        key,
        host: Arc::new(Scripted(world.clone())),
        providers: Providers {
            oauth2: Arc::new(Signed(world.clone())),
            extension: Arc::new(Signed(world.clone())),
        },
        uses: Some(Arc::new(uses)),
        clock,
        oauth_refresh: true,
        effects: effects.clone(),
    })
    .unwrap();
    Scene {
        home,
        db,
        accounts: Arc::new(accounts),
        world,
        effects,
    }
}

impl Scene {
    /// A signed-in account whose credential was granted `read:user`.
    async fn signed_in(
        &self,
        id: &str,
        kind: &str,
        project: Option<&str>,
        expires_in: Option<i64>,
    ) {
        let key = MasterKey::load(self.home.path()).await.unwrap();
        let mut blob = CredentialBlob::new(BTreeMap::new());
        blob.state = Some(json!({ "accessToken": "t" }));
        blob.granted_scopes = Some(vec!["read:user".into()]);
        let now = date::to_iso_string(START).unwrap();
        let account = NewAccount {
            id: id.into(),
            kind: kind.into(),
            project_id: project.map(str::to_owned),
            name: id.into(),
            credential: Some(seal_credential(&key, id, &blob).unwrap()),
            status: Some(AccountStatus::Ready),
            expires_at: expires_in.and_then(|ms| date::to_iso_string(START + ms)),
            created_at: now.clone(),
            updated_at: now.clone(),
            ..NewAccount::default()
        };
        let id = id.to_owned();
        self.db
            .call(move |session| {
                repository::insert(session.conn(), &account)?;
                Ok::<_, VaultError>(repository::touch(session.conn(), &id, &now)?)
            })
            .await
            .unwrap();
    }

    async fn state(&self, kind: &str, id: &str) -> String {
        let view = self.accounts.view(kind, id).await.unwrap();
        view.unwrap().state.to_owned()
    }

    async fn sealed(&self, id: &str) -> Option<Vec<u8>> {
        let id = id.to_owned();
        self.db
            .call(move |session| {
                let row = repository::get(session.conn(), &id)?.unwrap();
                Ok::<_, VaultError>(repository::read_credential(session.conn(), &row.id)?)
            })
            .await
            .unwrap()
    }
}

fn bearer_kind(kind: &str) -> Value {
    json!({ "kind": kind, "label": kind, "fields": {}, "secret": { "label": "Token" },
        "auth": { "scheme": "bearer" } })
}

fn github(kind: &str) -> Value {
    json!({ "kind": kind, "label": "GitHub account", "platform": "github", "fields": {},
        "auth": { "scheme": "bearer" },
        "provider": { "type": "oauth2", "scopes": ["read:user"] } })
}

fn levels() -> Vec<AccountDefinition> {
    vec![
        definition(bearer_kind("tavily"), None),
        definition(bearer_kind("repo-service"), Some("p1")),
    ]
}

fn hop() -> ApplyRequest {
    ApplyRequest {
        method: "GET".into(),
        url: url::Url::parse("https://acme.atlassian.net/x").unwrap(),
        headers: BTreeMap::new(),
        body: None,
        streamed: false,
    }
}

#[tokio::test]
async fn a_saved_secret_is_sealed_and_applied_and_the_account_can_be_edited() {
    let kind = json!({ "kind": "atlassian", "label": "Atlassian account",
        "fields": { "email": { "type": "string" } }, "secret": { "label": "API token" },
        "auth": { "scheme": "basic", "user": "email" } });
    let scene = scene(vec![definition(kind, None)]).await;
    let accounts = &scene.accounts;
    let mut input = save("atlassian", "Acme", None);
    input.fields.insert("email".into(), "a@acme.test".into());
    let saved = accounts.save(input).await.unwrap();
    assert_eq!(saved.level, "user");
    let view = accounts.views(None).await.unwrap().remove(0);
    assert_eq!(view.state, "needs_sign_in");
    accounts
        .set_secrets("atlassian", &saved.id, secret("token"))
        .await
        .unwrap();
    assert_eq!(scene.state("atlassian", &saved.id).await, "ready");
    let sealed = scene.sealed(&saved.id).await.unwrap();
    assert!(!sealed.windows(5).any(|window| window == b"token"));
    let applied = accounts
        .reader(None)
        .apply("atlassian", &saved.id, &hop())
        .await
        .unwrap()
        .unwrap();
    // base64 of `a@acme.test:token`
    assert_eq!(
        applied.headers["authorization"],
        "Basic YUBhY21lLnRlc3Q6dG9rZW4="
    );

    let renamed = SaveAccount {
        id: Some(saved.id.clone()),
        ..save("atlassian", "Renamed", None)
    };
    accounts.save(renamed).await.unwrap();
    let listed = accounts.reader(None).list("atlassian").await.unwrap();
    assert_eq!(listed[0].name, "Renamed");
    let unknown = accounts.save(save("jira", "x", None)).await.unwrap_err();
    assert!(code(unknown).1.contains("No extension defines"));
    let missing = SaveAccount {
        id: Some("missing".into()),
        ..save("atlassian", "x", None)
    };
    let missing = accounts.save(missing).await.unwrap_err();
    assert!(code(missing).1.contains("does not exist"));
    let wrong = BTreeMap::from([("wrong".to_owned(), "x".to_owned())]);
    let wrong = accounts.set_secrets("atlassian", &saved.id, wrong).await;
    assert!(code(wrong.unwrap_err()).1.contains("no secret 'wrong'"));
}

#[test]
fn kinds_are_unique_across_user_wide_definitions_only() {
    let twice = [
        definition(bearer_kind("tavily"), None),
        definition(bearer_kind("tavily"), None),
    ];
    assert!(assert_unique_kinds(&twice).unwrap_err().contains("both"));
    let projects = [
        definition(bearer_kind("repo-service"), Some("p1")),
        definition(bearer_kind("repo-service"), Some("p2")),
    ];
    assert_eq!(assert_unique_kinds(&projects), Ok(()));
}

#[tokio::test]
async fn a_user_scope_selection_never_reaches_a_project_account() {
    let scene = scene(levels()).await;
    let accounts = &scene.accounts;
    let user = accounts.save(save("tavily", "U", None)).await.unwrap();
    let one = accounts
        .save(save("tavily", "P1", Some("p1")))
        .await
        .unwrap();
    let two = accounts
        .save(save("tavily", "P2", Some("p2")))
        .await
        .unwrap();
    assert_eq!(
        (one.level, one.project_id.as_deref()),
        ("project", Some("p1"))
    );
    let reader = accounts.reader(Some("p1"));
    assert!(
        reader
            .get("tavily", &one.id, false)
            .await
            .unwrap()
            .is_some()
    );
    assert!(reader.get("tavily", &one.id, true).await.unwrap().is_none());
    assert!(
        reader
            .get("tavily", &user.id, true)
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        reader
            .get("tavily", &two.id, false)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(accounts.views(Some("p1")).await.unwrap().len(), 2);
    assert_eq!(accounts.views(None).await.unwrap().len(), 3);
}

#[tokio::test]
async fn a_project_defined_kind_stays_in_its_project() {
    let scene = scene(levels()).await;
    let accounts = &scene.accounts;
    let refused = |error: AccountError| {
        let (_, message) = code(error);
        assert!(message.contains("defined by a project"), "{message}");
    };
    for project in [None, Some("p2")] {
        let saved = accounts.save(save("repo-service", "x", project)).await;
        refused(saved.unwrap_err());
    }
    let account = accounts.save(save("repo-service", "ok", Some("p1")));
    let account = account.await.unwrap();
    for project in [None, Some("p2")] {
        let moved = accounts.move_to("repo-service", &account.id, project).await;
        refused(moved.map(drop).unwrap_err());
    }
    let copied = accounts.duplicate("repo-service", &account.id, None, None);
    refused(copied.await.unwrap_err());
}

#[tokio::test]
async fn moving_copying_and_clearing_handle_the_credential() {
    let scene = scene(levels()).await;
    let accounts = &scene.accounts;
    let id = accounts.save(save("tavily", "A", None)).await.unwrap().id;
    accounts
        .set_secrets("tavily", &id, secret("key"))
        .await
        .unwrap();
    accounts.move_to("tavily", &id, Some("p1")).await.unwrap();
    let user = accounts.reader(None);
    assert!(user.get("tavily", &id, false).await.unwrap().is_none());
    let project = accounts.reader(Some("p1"));
    assert!(project.apply("tavily", &id, &hop()).await.unwrap().is_ok());
    accounts.move_to("tavily", &id, None).await.unwrap();
    let nowhere = accounts.move_to("tavily", &id, Some("nope")).await;
    assert!(
        code(nowhere.map(drop).unwrap_err())
            .1
            .contains("does not exist")
    );

    let copy = accounts.duplicate("tavily", &id, Some("p2"), None);
    let copy = copy.await.unwrap();
    assert_ne!(copy.id, id);
    assert_eq!(copy.project_id.as_deref(), Some("p2"));
    assert_eq!(copy.name, "A (copy)");
    assert_ne!(scene.sealed(&copy.id).await, scene.sealed(&id).await);
    let applied = accounts
        .reader(Some("p2"))
        .apply("tavily", &copy.id, &hop())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(applied.headers["authorization"], "Bearer key");
    let bare = accounts.save(save("tavily", "B", None)).await.unwrap();
    let bare = accounts.duplicate("tavily", &bare.id, None, None);
    let bare = bare.await.unwrap();
    assert_eq!(scene.state("tavily", &bare.id).await, "needs_sign_in");

    accounts.clear_credentials("tavily", &id).await.unwrap();
    assert_eq!(scene.sealed(&id).await, None);
    assert_eq!(scene.state("tavily", &id).await, "needs_sign_in");
}

#[tokio::test]
async fn an_account_of_a_removed_definition_is_unavailable_and_names_the_extension() {
    let scene = scene(vec![definition(github("github-device"), None)]).await;
    scene.signed_in("a", "github-device", None, None).await;
    scene.world.definitions.lock().unwrap().clear();
    let view = scene.accounts.view("github-device", "a").await.unwrap();
    let view = view.unwrap();
    assert_eq!(view.state, "unavailable");
    let error = view.error.unwrap();
    assert!(
        error.contains("the GitHub extension that is off or gone"),
        "{error}"
    );
    let reader = scene.accounts.reader(None);
    assert_eq!(
        reader.apply("github-device", "a", &hop()).await.unwrap(),
        Err(AccountState::Unavailable)
    );
    let state = reader.state("github-device", "a").await.unwrap();
    assert_eq!(state, AccountState::Unavailable);
}

#[tokio::test]
async fn an_enabled_extension_that_adds_scopes_needs_a_new_sign_in() {
    let scene = scene(vec![definition(github("github-device"), None)]).await;
    scene.signed_in("a", "github-device", None, None).await;
    let enable = |level: &str, ids: Vec<&'static str>| {
        let mut enabled = scene.world.enabled.lock().unwrap();
        enabled.insert(level.to_owned(), ids);
    };
    assert_eq!(scene.state("github-device", "a").await, "ready");
    enable("", vec!["csv-sync"]);
    let view = scene.accounts.view("github-device", "a").await.unwrap();
    let view = view.unwrap();
    assert_eq!(view.state, "needs_sign_in");
    let error = view.error.unwrap();
    assert!(error.contains("more permissions: repo"), "{error}");
    enable("", vec!["other"]);
    assert_eq!(scene.state("github-device", "a").await, "ready");
    enable("", Vec::new());
    assert_eq!(scene.state("github-device", "a").await, "ready");

    enable("", vec!["csv-sync"]);
    scene
        .signed_in("proj", "github-device", Some("p1"), None)
        .await;
    assert_eq!(scene.state("github-device", "a").await, "needs_sign_in");
    assert_eq!(scene.state("github-device", "proj").await, "ready");
}

#[tokio::test]
async fn a_projects_definition_of_a_platform_is_offered_only_there() {
    let scene = scene(vec![
        definition(github("github-device"), None),
        definition(github("work-gh-token"), Some("p1")),
    ])
    .await;
    let kinds = |project| {
        let kinds = scene.accounts.reader(project).platform_kinds("github");
        let names = kinds
            .iter()
            .map(|kind| kind["kind"].as_str().unwrap().to_owned());
        names.collect::<Vec<_>>()
    };
    assert_eq!(kinds(Some("p1")), ["github-device", "work-gh-token"]);
    assert_eq!(kinds(Some("p2")), ["github-device"]);
    assert_eq!(kinds(None), ["github-device"]);
    assert_eq!(scene.accounts.all().platform_kinds("github").len(), 2);
}

#[derive(Default)]
struct Bell(Mutex<Vec<String>>);

impl JobNotices for Bell {
    fn report(&self, job: &str, key: &str, title: &str, message: &str, page: &str) {
        let line = format!("{job}|{key}|{title}|{message}|{page}");
        self.0.lock().unwrap().push(line);
    }
    fn clear(&self, job: &str, key: &str) {
        self.0.lock().unwrap().push(format!("clear {job}:{key}"));
    }
}

#[test]
fn the_refresh_job_is_a_five_minute_sweep_with_a_bounded_run() {
    assert_eq!(refresh::JOB_ID, "accounts.credential-refresh");
    assert_eq!(refresh::JOB_INTERVAL.as_secs(), 5 * 60);
    assert!(!refresh::JOB_TIMEOUT.is_zero() && refresh::JOB_TIMEOUT < refresh::JOB_INTERVAL);
}

#[tokio::test]
async fn the_sweep_summarizes_and_reports_the_accounts_that_need_sign_in() {
    let kind = json!({ "kind": "svc", "label": "Service", "provider": "extension" });
    let scene = scene(vec![definition(kind, None)]).await;
    for (id, expires) in [("a1", 1), ("a2", 2), ("a3", 3)] {
        scene
            .signed_in(id, "svc", None, Some(expires * 60_000))
            .await;
    }
    scene.world.refreshes.lock().unwrap().extend([
        Ok(Outcome::NeedsSignIn(Some("Revoked.".into()))),
        Ok(Outcome::Failed(None)),
        Ok(Outcome::Ready(Ready::default())),
    ]);
    let (bell, client) = (Bell::default(), Recorder::default());
    let summary = refresh::run(&scene.accounts, &bell, &client, CancellationToken::new());
    assert_eq!(summary.await.unwrap(), "Refreshed 1 of 3; 2 need sign-in.");
    let reported = bell.0.lock().unwrap().clone();
    let heads: Vec<String> = reported
        .iter()
        .map(|line| {
            let parts: Vec<&str> = line.split('|').collect();
            format!("{}|{}|{}|{}", parts[0], parts[1], parts[2], parts[4])
        })
        .collect();
    assert_eq!(
        heads,
        [
            "accounts.credential-refresh|a1|a1 needs sign-in|accounts",
            "accounts.credential-refresh|a2|a2 stopped working|accounts",
        ]
    );
    let text = reported.join("\n").to_lowercase();
    assert!(
        !text.contains("token") && !text.contains("secret"),
        "{text}"
    );
    let changed: Vec<String> = scene.effects.take();
    assert!(changed.contains(&"account_changed a1".to_owned()));
    assert!(changed.contains(&"account_changed a2".to_owned()));
    assert_eq!(client.take(), ["accounts.changed", "accounts.changed"]);
}

#[tokio::test]
async fn an_unreachable_service_is_tried_again() {
    let kind = json!({ "kind": "svc", "label": "Service", "provider": "extension" });
    let scene = scene(vec![definition(kind, None)]).await;
    scene.signed_in("a1", "svc", None, Some(60_000)).await;
    let down = Err(ProviderError::Transient("down".into()));
    scene.world.refreshes.lock().unwrap().push_back(down);
    let (bell, client) = (Bell::default(), Recorder::default());
    let summary = refresh::run(&scene.accounts, &bell, &client, CancellationToken::new());
    assert_eq!(
        summary.await.unwrap(),
        "Refreshed 0 of 1; 1 unreachable, will retry."
    );
}

#[tokio::test]
async fn a_notice_is_cleared_once_the_account_is_ready_or_gone() {
    let scene = scene(vec![definition(bearer_kind("svc"), None)]).await;
    let accounts = &scene.accounts;
    let ready = accounts.save(save("svc", "ready", None)).await.unwrap().id;
    accounts
        .set_secrets("svc", &ready, secret("t"))
        .await
        .unwrap();
    let broken = accounts.save(save("svc", "broken", None)).await.unwrap().id;
    let bell = Bell::default();
    for id in [ready.as_str(), &broken, "deleted"] {
        refresh::reconcile_notice(accounts, &bell, "svc", id)
            .await
            .unwrap();
    }
    assert_eq!(
        *bell.0.lock().unwrap(),
        [
            format!("clear accounts.credential-refresh:{ready}"),
            "clear accounts.credential-refresh:deleted".to_owned(),
        ]
    );
}

/// The other cases of `integration-health.service.test.ts`. The `extensionAccountTester`
/// cases belong to the server's `AccountTests` adapter.
#[tokio::test]
async fn only_testable_kinds_are_checked_and_a_change_drops_the_result() {
    let mut testable = bearer_kind("atlassian");
    testable["test"] = true.into();
    testable["fields"] = json!({ "siteUrl": { "type": "string" } });
    let scene = scene(vec![
        definition(testable, None),
        definition(bearer_kind("tavily"), None),
    ])
    .await;
    let accounts = &scene.accounts;
    let id = accounts
        .save(save("atlassian", "NER", None))
        .await
        .unwrap()
        .id;
    accounts
        .set_secrets("atlassian", &id, secret("t"))
        .await
        .unwrap();
    let other = accounts.save(save("tavily", "T", None)).await.unwrap().id;
    let tests = Arc::new(Tests::default());
    let health = IntegrationHealth::new(accounts.clone(), tests.clone(), Arc::new(|| START));
    let result = health.check("atlassian", &id).await.unwrap();
    assert_eq!(result["status"], "ok");
    assert_eq!(*tests.0.lock().unwrap(), std::slice::from_ref(&id));
    assert_eq!(health.list().await.unwrap(), vec![result]);
    let untestable = health.check("tavily", &other).await.unwrap_err();
    assert!(code(untestable).1.contains("cannot be tested"));

    health.forget("atlassian", &id);
    assert!(health.list().await.unwrap().is_empty());
    health.check("atlassian", &id).await.unwrap();
    accounts.clear_credentials("atlassian", &id).await.unwrap();
    assert!(health.list().await.unwrap().is_empty());
    let refused = health.check("atlassian", &id).await.unwrap_err();
    assert!(code(refused).1.contains("Sign in or add"));
    accounts
        .set_secrets("atlassian", &id, secret("t"))
        .await
        .unwrap();
    assert_eq!(health.list().await.unwrap().len(), 1);
    let mut moved = SaveAccount {
        id: Some(id.clone()),
        ..save("atlassian", "NER", None)
    };
    moved
        .fields
        .insert("siteUrl".into(), "https://other".into());
    accounts.save(moved).await.unwrap();
    assert!(health.list().await.unwrap().is_empty());
}
