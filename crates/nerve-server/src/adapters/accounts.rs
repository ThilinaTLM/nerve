//! What `nerve-pi`'s accounts, sign-ins and provider catalog ask of
//! the rest of the server, and the assembly of its operations.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use anyhow::Context;
use nerve_config::home::{HomeDocument, HomeSettings};
use nerve_net::UrlGuard;
use nerve_pi::accounts::extension::ExtensionProvider;
use nerve_pi::accounts::health::IntegrationHealth;
use nerve_pi::accounts::oauth2::OAuth2Provider;
use nerve_pi::accounts::service::{AccountsDeps, AccountsService, Providers};
use nerve_pi::accounts::uses::PlatformUses;
use nerve_pi::accounts::vault::Clock;
use nerve_pi::catalog::Catalog;
use nerve_pi::credentials::{CredentialKey, CredentialStore, ProviderCredentials};
use nerve_pi::effects::AccountEffects;
use nerve_pi::operations::Operations;
use nerve_pi::ports::{HeaderSecrets, Notices, PortFuture};
use nerve_pi::provider_catalog::{Change, ProviderConfig};
use nerve_pi::sidecar::Sidecar;
use nerve_pi::signin::SignInService;
use nerve_pi::usage::{Endpoints, UsageService};
use nerve_protocol::ports::NoticeSink;
use nerve_storage::db::Db;
use nerve_storage::secrets::{MasterKey, SecretStore};
use serde_json::Value;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;

use crate::adapters::extensions::{Extensions, Kinds, Tests};
use crate::adapters::facts::Facts;
use crate::ws::hub::Hub;
use nerve_extensions::host::SandboxCredentials;

struct ClientNotices(Arc<Hub>);

impl Notices for ClientNotices {
    fn publish<'a>(&'a self, kind: &'a str, data: Value) -> PortFuture<'a, ()> {
        Box::pin(async move { self.0.publish(kind, data) })
    }
}

/// The `providers.json` document of the home configuration.
pub struct ProviderSettings {
    home: HomeSettings,
    /// One change at a time, from reading to writing.
    writes: Mutex<()>,
}

impl ProviderSettings {
    pub fn new(home: HomeSettings) -> Self {
        ProviderSettings {
            home,
            writes: Mutex::default(),
        }
    }

    pub fn document(&self) -> Value {
        self.home.current().get(HomeDocument::Providers).clone()
    }
}

impl ProviderConfig for ProviderSettings {
    fn current(&self) -> PortFuture<'_, Value> {
        Box::pin(async { self.document() })
    }

    fn update(&self, change: Change) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(async move {
            let _writing = self.writes.lock().await;
            let next = change(&self.document());
            self.home
                .save_providers(next)
                .await
                .map_err(|error| error.to_string())?;
            Ok(self.document())
        })
    }
}

pub struct AccountsContext<'a> {
    pub facts: Arc<Facts>,
    pub home: &'a Path,
    pub db: Db,
    pub hub: Arc<Hub>,
    pub sidecar: Arc<Sidecar>,
    pub catalog: Arc<Catalog>,
    pub credentials: Arc<CredentialStore>,
    pub providers: Arc<ProviderSettings>,
    pub header_secrets: Arc<dyn HeaderSecrets>,
    pub effects: Arc<dyn AccountEffects>,
    pub oauth_refresh: bool,
    pub extensions: &'a Extensions,
    /// Generated while the other services start, because it takes long.
    pub key: JoinHandle<Result<CredentialKey, String>>,
}

pub async fn operations(context: AccountsContext<'_>) -> anyhow::Result<Operations> {
    let notices: Arc<dyn Notices> = Arc::new(ClientNotices(context.hub.clone()));
    let clock: Clock = Arc::new(|| {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        now.map_or(0, |elapsed| elapsed.as_millis() as i64)
    });
    let key = MasterKey::load_or_create(context.home)
        .await
        .context("cannot read the master key")?;
    let db = context.db.clone();
    let kinds = Arc::new(Kinds {
        catalog: context.extensions.catalog.clone(),
        settings: context.extensions.settings.clone(),
        facts: context.facts.clone(),
        db,
    });
    let accounts = AccountsService::new(AccountsDeps {
        db: context.db,
        key,
        host: kinds.clone(),
        providers: Providers {
            oauth2: Arc::new(OAuth2Provider::new(UrlGuard::default(), false)),
            extension: Arc::new(ExtensionProvider::new(
                Arc::new(SandboxCredentials),
                UrlGuard::default(),
                false,
            )),
        },
        uses: Some(Arc::new(PlatformUses::new(kinds, clock.clone()))),
        clock: clock.clone(),
        oauth_refresh: context.oauth_refresh,
        effects: context.effects.clone(),
    })
    .map_err(anyhow::Error::msg)?;
    let accounts = Arc::new(accounts);
    context.extensions.bind_accounts(accounts.clone());
    let tests = Arc::new(Tests {
        engine: context.extensions.engine.clone(),
        service: OnceLock::from(accounts.clone()),
        hub: context.hub.clone(),
    });
    let credentials = Arc::new(ProviderCredentials::new(
        context.credentials,
        SecretStore::new(context.home),
        context.sidecar,
        context.catalog.clone(),
        context.effects.clone(),
    ));
    let credential_key = context.key.await?.map_err(anyhow::Error::msg)?;
    Ok(Operations {
        health: Arc::new(IntegrationHealth::new(accounts.clone(), tests, clock)),
        accounts,
        sign_in: SignInService::new(notices.clone()),
        key: Arc::new(credential_key),
        usage: Arc::new(UsageService::new(
            &context.home.join("cache/usage"),
            credentials.clone(),
            notices.clone(),
            Endpoints::default(),
        )),
        credentials,
        providers: context.providers,
        header_secrets: context.header_secrets,
        catalog: context.catalog,
        notices,
        effects: context.effects,
    })
}
