//! The operations and auth route handlers: what they answer, and that each cause of a change
//! calls its effect once, before the client notice.

use super::*;
use crate::accounts::health::{AccountTests, TestResult};
use crate::accounts::provider::{
    Applied, ApplyRequest, CredentialProvider, Outcome, ProviderAccount, ProviderError, Ready,
    StaticProvider,
};
use crate::accounts::refresh::{self, JobNotices};
use crate::accounts::service::{
    AccountHost, AccountRecord, AccountsDeps, AccountsService, Providers,
};
use crate::accounts::{blob::CredentialBlob, levels::AccountDefinition, vault::VaultError};
use crate::credentials::{BridgeHost, CredentialStore};
use crate::ports::{PortFuture, SecretError};
use crate::provider_catalog::Change;
use crate::sidecar::Sidecar;
use crate::signin::SignInInteraction;
use crate::test_support::{Recorder, real_sidecar};
use crate::usage::{Endpoints, UsageService};
use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use aws_lc_rs::rsa::{OAEP_SHA256_MGF1SHA256, OaepPublicEncryptingKey, PublicEncryptingKey};
use nerve_compat::base64;
use nerve_storage::db::Db;
use nerve_storage::secrets::{MasterKey, SecretStore};
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

const START: i64 = 1_767_225_600_000; // 2026-01-01T00:00:00.000Z

struct Host;

impl AccountHost for Host {
    fn definitions(&self) -> Vec<AccountDefinition> {
        let definition = |kind: Value| AccountDefinition {
            kind: Arc::new(kind),
            project_id: None,
            credentials: None,
        };
        vec![
            definition(
                json!({ "kind": "token", "label": "Token", "test": true, "fields": {},
                "secret": { "label": "Token" }, "auth": { "scheme": "bearer" } }),
            ),
            definition(json!({ "kind": "signs", "label": "Signs in", "fields": {},
                "provider": { "type": "oauth2" } })),
        ]
    }
    fn project_exists<'a>(&'a self, _: &'a str) -> PortFuture<'a, bool> {
        Box::pin(async { true })
    }
    fn validate_field(&self, _: &Value, value: &Value) -> Result<Value, String> {
        Ok(value.clone())
    }
}

/// Signs in with a token of an hour; refreshing then finds the sign-in gone.
struct SignsIn;

impl CredentialProvider for SignsIn {
    fn sign_in<'a>(
        &'a self,
        _: &'a ProviderAccount,
        _: &'a BTreeMap<String, String>,
        _: Option<SignInInteraction>,
    ) -> PortFuture<'a, Result<Outcome, ProviderError>> {
        let expires_at = nerve_compat::date::to_iso_string(START + 3_600_000);
        Box::pin(async {
            Ok(Outcome::Ready(Ready {
                state: Some(json!({})),
                expires_at,
                ..Ready::default()
            }))
        })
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
        Box::pin(async { Ok(Outcome::NeedsSignIn(None)) })
    }
    fn can_refresh(&self, _: &CredentialBlob, _: &ProviderAccount) -> bool {
        true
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

struct Tests;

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
    fn publish<'a>(&'a self, _: &'a str, _: &'a str) -> PortFuture<'a, ()> {
        Box::pin(async {})
    }
}

/// `providers.json` in memory.
struct Config(Mutex<Value>);

impl ProviderConfig for Config {
    fn current(&self) -> PortFuture<'_, Value> {
        let current = self.0.lock().unwrap().clone();
        Box::pin(async { current })
    }
    fn update(&self, change: Change) -> PortFuture<'_, Result<Value, String>> {
        let mut config = self.0.lock().unwrap();
        *config = change(&config);
        let next = config.clone();
        Box::pin(async { Ok(next) })
    }
}

struct NoHeaders;

impl HeaderSecrets for NoHeaders {
    fn get<'a>(&'a self, _: &'a str) -> PortFuture<'a, Result<Option<String>, SecretError>> {
        Box::pin(async { Ok(None) })
    }
}

struct Jobs;

impl JobNotices for Jobs {
    fn report(&self, _: &str, _: &str, _: &str, _: &str, _: &str) {}
    fn clear(&self, _: &str, _: &str) {}
}

struct Fixture {
    _home: tempfile::TempDir,
    _bundle: tempfile::TempDir,
    operations: Operations,
    log: Arc<Recorder>,
    now: Arc<AtomicI64>,
    secrets: SecretStore,
}

async fn fixture() -> Fixture {
    let home = tempfile::tempdir().unwrap();
    let db = Db::open(home.path().join("db.sqlite"), Arc::new(|_| {})).unwrap();
    let project = "INSERT INTO project VALUES ('proj-a', 'a', '/a', 'now', 'now')";
    db.call(move |session| Ok::<_, VaultError>(session.conn().execute_batch(project)?))
        .await
        .unwrap();
    let key = MasterKey::load_or_create(home.path()).await.unwrap();
    let log = Arc::new(Recorder::default());
    let now = Arc::new(AtomicI64::new(START));
    let clock: crate::accounts::vault::Clock = {
        let now = now.clone();
        Arc::new(move || now.load(Ordering::SeqCst))
    };
    let accounts = AccountsService::new(AccountsDeps {
        db,
        key,
        host: Arc::new(Host),
        providers: Providers {
            oauth2: Arc::new(SignsIn),
            extension: Arc::new(StaticProvider),
        },
        uses: None,
        clock: clock.clone(),
        oauth_refresh: true,
        effects: log.clone(),
    })
    .unwrap();
    let accounts = Arc::new(accounts);

    let secrets = SecretStore::new(home.path());
    let store = Arc::new(CredentialStore::new(secrets.clone()));
    let bridge = BridgeHost::new(store.clone(), home.path().join("models.json"), log.clone());
    let (bundle, config) = real_sidecar();
    let sidecar = Arc::new(Sidecar::start(config, Arc::new(bridge)));
    let catalog = Arc::new(Catalog::default());
    let credentials = Arc::new(ProviderCredentials::new(
        store,
        secrets.clone(),
        sidecar,
        catalog.clone(),
        log.clone(),
    ));
    credentials.reload_catalog().await.unwrap();
    let usage = UsageService::new(
        &home.path().join("usage"),
        credentials.clone(),
        log.clone(),
        Endpoints::default(),
    );
    let operations = Operations {
        health: Arc::new(IntegrationHealth::new(
            accounts.clone(),
            Arc::new(Tests),
            clock,
        )),
        accounts,
        sign_in: SignInService::new(log.clone()),
        key: Arc::new(CredentialKey::generate().unwrap()),
        credentials,
        providers: Arc::new(Config(Mutex::new(json!({})))),
        header_secrets: Arc::new(NoHeaders),
        catalog,
        usage: Arc::new(usage),
        notices: log.clone(),
        effects: log.clone(),
    };
    Fixture {
        _home: home,
        _bundle: bundle,
        operations,
        log,
        now,
        secrets,
    }
}

/// What a client sends for `secret`: RSA-OAEP around an AES-GCM key.
fn seal(operations: &Operations, secret: &str) -> Value {
    let public = operations.key.public();
    let der = base64::decode(&public.public_key);
    let public_key = OaepPublicEncryptingKey::new(PublicEncryptingKey::from_der(&der).unwrap());
    let (aes, iv) = ([7_u8; 32], [1_u8; 12]);
    let mut wrapped = vec![0; 512];
    let wrapped = public_key
        .unwrap()
        .encrypt(&OAEP_SHA256_MGF1SHA256, &aes, &mut wrapped, None)
        .unwrap();
    let mut sealed = secret.as_bytes().to_vec();
    LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &aes).unwrap())
        .seal_in_place_append_tag(Nonce::assume_unique_for_key(iv), Aad::empty(), &mut sealed)
        .unwrap();
    json!({ "keyId": public.key_id, "encryptedKey": base64::encode(wrapped),
        "iv": base64::encode(&iv), "ciphertext": base64::encode(&sealed) })
}

fn changed(id: &str) -> [String; 2] {
    [format!("account_changed {id}"), "accounts.changed".into()]
}

async fn call(operations: &Operations, method: &str, params: Value) -> Value {
    operations.call(method, &params).await.unwrap()
}

#[tokio::test]
async fn each_account_cause_reports_its_effect_once_before_the_notice() {
    let Fixture {
        operations, log, ..
    } = &fixture().await;
    let save = json!({ "kind": "token", "name": "A",
        "secrets": { "secret": seal(operations, "s3cret") } });
    let saved = call(operations, "accounts.save", save).await;
    assert_eq!(saved["account"]["state"], "ready");
    let id = saved["account"]["id"].as_str().unwrap();
    assert_eq!(log.take(), changed(id));
    let params = json!({ "kind": "token", "id": id });

    let tested = call(operations, "accounts.test", params.clone()).await;
    assert_eq!(tested["health"]["status"], "ok");
    let health = || call(operations, "accounts.health.list", json!({}));
    assert_eq!(health().await["health"][0]["accountId"], id);

    let moved = json!({ "kind": "token", "id": id, "projectId": "proj-a" });
    call(operations, "accounts.move", moved).await;
    assert_eq!(log.take(), changed(id));
    let copy = call(operations, "accounts.duplicate", params.clone()).await;
    let copy = copy["account"]["id"].as_str().unwrap();
    assert_eq!(log.take(), changed(copy));

    call(operations, "accounts.clearCredentials", params.clone()).await;
    assert_eq!(log.take(), changed(id));
    assert_eq!(health().await["health"], json!([]));
    let deleted = call(operations, "accounts.delete", params.clone()).await;
    assert_eq!(deleted, json!({ "deleted": true }));
    assert_eq!(log.take(), changed(id));
    // Nothing changed: nothing is reported.
    call(operations, "accounts.delete", params).await;
    assert_eq!(log.take(), Vec::<String>::new());

    let listed = call(operations, "accounts.list", json!({})).await;
    assert_eq!(listed["accounts"].as_array().unwrap().len(), 1);
    assert_eq!(listed["kinds"][0]["kind"], "token");
}

#[tokio::test]
async fn a_stale_key_fails_before_anything_is_written() {
    let Fixture {
        operations, log, ..
    } = &fixture().await;
    let mut envelope = seal(operations, "x");
    envelope["keyId"] = "stale".into();
    let save = json!({ "kind": "token", "name": "A", "secrets": { "secret": envelope } });
    let refused = operations.call("accounts.save", &save).await.unwrap_err();
    assert_eq!(refused.code, "CREDENTIAL_KEY_STALE");
    let listed = call(operations, "accounts.list", json!({})).await;
    assert_eq!(listed["accounts"], json!([]));
    assert_eq!(log.take(), Vec::<String>::new());
    let unknown = operations.call("accounts.nothing", &json!({})).await;
    assert_eq!(unknown.unwrap_err().code, "NOT_FOUND");
}

async fn wait_for(log: &Recorder, last: &str) {
    for _ in 0..400 {
        if log
            .0
            .lock()
            .unwrap()
            .last()
            .is_some_and(|entry| entry == last)
        {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("no {last}: {:?}", log.0.lock().unwrap());
}

#[tokio::test]
async fn a_sign_in_and_a_failed_refresh_sweep_are_account_changes() {
    let Fixture {
        operations,
        log,
        now,
        ..
    } = &fixture().await;
    let save = json!({ "kind": "signs", "name": "S" });
    let saved = call(operations, "accounts.save", save).await;
    let id = saved["account"]["id"].as_str().unwrap();
    log.take();
    let params = json!({ "kind": "signs", "id": id });
    let started = call(operations, "accounts.signIn", params).await;
    assert_eq!(started["flow"]["account"]["id"], id);
    wait_for(log, "accounts.changed").await;
    let mut entries = log.take();
    entries.retain(|entry| entry != "auth.oauth_flow_updated");
    assert_eq!(entries, changed(id));

    operations.accounts.vault.touch(id);
    now.fetch_add(3_500_000, Ordering::SeqCst);
    let sweep = refresh::run(
        &operations.accounts,
        &Jobs,
        &**log,
        CancellationToken::new(),
    );
    assert_eq!(sweep.await.unwrap(), "Refreshed 0 of 1; 1 need sign-in.");
    assert_eq!(log.take(), changed(id));
}

#[tokio::test]
async fn catalog_and_key_changes_report_their_causes() {
    let Fixture {
        operations,
        log,
        secrets,
        ..
    } = &fixture().await;
    let provider = json!({ "id": "local", "displayName": "Local", "api": "openai-completions",
        "baseUrl": "http://l", "headers": {} });
    let model = json!({ "provider": "local", "modelId": "m", "name": "M", "reasoning": false,
        "supportedThinkingLevels": ["off"], "input": ["text"], "cost": {}, "contextWindow": 1,
        "maxTokens": 1 });
    let catalog_changed = [
        "provider_catalog_changed local",
        "providers.catalog_changed",
        "auth.providers_changed",
    ];
    let catalog = call(operations, "providerCatalog.custom.upsert", provider).await;
    assert_eq!(catalog["providers"][0]["id"], "local");
    assert_eq!(log.take(), catalog_changed);
    call(operations, "providerCatalog.model.upsert", model).await;
    assert_eq!(log.take(), catalog_changed);
    let listed = call(operations, "model.list", json!({})).await;
    let models = listed["models"].as_array().unwrap();
    assert!(models.iter().any(|model| model["label"] == "M (local)"));

    let body = json!({ "provider": "local", "apiKey": "plain" });
    operations.set_provider_key(&body).await.unwrap();
    assert_eq!(
        log.take(),
        [
            "provider_credentials_changed local",
            "secrets.provider_key_set",
            "auth.providers_changed",
        ]
    );
    let sealed = json!({ "provider": "local", "encryptedApiKey": seal(operations, "sealed") });
    operations.set_provider_key(&sealed).await.unwrap();
    let stored = secrets.get("provider:local:apiKey").await.unwrap();
    assert_eq!(stored.as_deref(), Some("sealed"));
    log.take();
    let body = json!({ "provider": "local" });
    let empty = operations.set_provider_key(&body);
    let refused = empty.await.unwrap_err().message;
    assert!(refused.contains("Provide exactly one of apiKey or encryptedApiKey."));
    let keys = operations.provider_keys().await.unwrap();
    let keys = keys["keys"].as_array().unwrap();
    let local = keys.iter().find(|key| key["provider"] == "local").unwrap();
    assert_eq!(local["configured"], true);
    let listed = operations.auth_providers().await.unwrap();
    assert_eq!(
        listed,
        call(operations, "auth.providers.list", json!({})).await
    );

    operations.delete_provider_key("local").await.unwrap();
    assert_eq!(
        log.take(),
        [
            "provider_credentials_changed local",
            "secrets.provider_key_deleted",
            "auth.providers_changed",
        ]
    );
    operations.delete_auth_provider("local").await.unwrap();
    assert_eq!(
        log.take(),
        [
            "provider_credentials_changed local",
            "auth.credential_deleted",
            "auth.providers_changed",
        ]
    );

    let params = json!({ "provider": "local", "modelId": "m" });
    call(operations, "providerCatalog.model.delete", params).await;
    assert_eq!(log.take(), catalog_changed);
    let params = json!({ "id": "local" });
    let catalog = call(operations, "providerCatalog.custom.delete", params).await;
    assert_eq!(catalog["providers"], json!([]));
    assert_eq!(log.take(), catalog_changed);
    assert_eq!(
        call(operations, "providerCatalog.get", json!({})).await,
        catalog
    );
    let usage = call(operations, "usage.subscription.get", json!({})).await;
    assert_eq!(usage, json!({ "usage": [] }));
}

#[tokio::test]
async fn the_flow_routes_answer_and_report_errors() {
    let Fixture { operations, .. } = &fixture().await;
    let public = operations.credential_key().unwrap();
    assert_eq!(public["algorithm"], "RSA-OAEP-256+A256GCM");
    let unknown = operations.start_flow("nobody").await.unwrap_err();
    assert_eq!(
        (unknown.status, unknown.code),
        (404, "OAUTH_PROVIDER_NOT_FOUND")
    );
    assert_eq!(operations.flow("gone").await.unwrap_err().status, 404);
    assert_eq!(
        operations.cancel_flow("gone").await.unwrap_err().status,
        404
    );

    // It asks which way to sign in before it reaches any service.
    let started = operations.start_flow("openai-codex").await.unwrap();
    let id = started["flow"]["flowId"].as_str().unwrap();
    let again = operations.start_flow("openai-codex").await.unwrap_err();
    assert_eq!(again.code, "OAUTH_FLOW_ACTIVE");
    let stale = FlowResponse::Select {
        interaction_id: "stale".into(),
        selected_id: "browser".into(),
    };
    assert!(operations.respond_flow(id, stale).await.is_err());
    let cancelled = operations.cancel_flow(id).await.unwrap();
    assert_eq!(cancelled["flow"]["state"], "cancelled");
    let read = operations.flow(id).await.unwrap();
    assert_eq!(read["flow"]["state"], "cancelled");
}
