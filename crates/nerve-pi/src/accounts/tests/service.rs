use super::*;
use crate::accounts::health::{AccountTests, IntegrationHealth, TestResult};
use crate::accounts::refresh::{self, JobNotices};
use crate::accounts::uses::PlatformUseInputs;
use crate::test_support::Recorder;
use serde_json::json;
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
