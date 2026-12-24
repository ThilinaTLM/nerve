//! Accounts of extension account kinds, in the `account` table; their credentials are the
//! vault's. Port of `domains/accounts/accounts.service.ts`.

use super::levels::{AccountDefinition, definition_of, level_of, visible_to};
use super::provider::{
    Applied, ApplyRequest, CredentialCode, CredentialProvider, Outcome, ProviderAccount,
    StaticProvider, secret_fields,
};
use super::repository::{self, AccountRow, AccountStatus, NewAccount};
use super::uses::{PlatformUses, with_scope_union};
use super::vault::{AccountState, Clock, CredentialVault, Definitions, VaultError, VaultState};
use crate::effects::AccountEffects;
use crate::ports::PortFuture;
use crate::signin::SignInInteraction;
use nerve_compat::{date, text, utf16};
use nerve_storage::db::Db;
use nerve_storage::secrets::MasterKey;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

/// What accounts ask the rest of the server; `nerve-server` holds the adapter.
pub trait AccountHost: Send + Sync {
    /// The kinds the registered extensions define, user-wide or per project.
    fn definitions(&self) -> Vec<AccountDefinition>;
    fn project_exists<'a>(&'a self, project_id: &'a str) -> PortFuture<'a, bool>;
    /// The extension that defines (or defined) a kind, to say who an account waits for.
    fn extension_of_kind(&self, _kind: &str) -> Option<String> {
        None
    }
    /// `validateField` of the settings contracts: the normalized value or what is wrong.
    fn validate_field(&self, field: &Value, value: &Value) -> Result<Value, String>;
}

/// The providers of the kinds that have a `provider`; typed-in secrets need none.
#[derive(Clone)]
pub struct Providers {
    pub oauth2: Arc<dyn CredentialProvider>,
    pub extension: Arc<dyn CredentialProvider>,
}

#[derive(Debug, thiserror::Error)]
pub enum AccountError {
    /// An `ApplicationError` of the released server.
    #[error("{message}")]
    Rejected {
        status: u16,
        code: &'static str,
        message: String,
    },
    #[error(transparent)]
    Vault(#[from] VaultError),
}

pub(crate) fn rejected(
    status: u16,
    code: &'static str,
    message: impl Into<String>,
) -> AccountError {
    AccountError::Rejected {
        status,
        code,
        message: message.into(),
    }
}

/// An account as extension host code sees it; the credential is never part of it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountRecord {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub fields: Map<String, Value>,
    pub level: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identity: Option<BTreeMap<String, String>>,
}

/// An account as the app sees it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub kind: String,
    pub id: String,
    pub name: String,
    pub fields: Map<String, Value>,
    pub level: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SaveAccount {
    pub kind: String,
    /// Set to update the name and fields of an existing account.
    pub id: Option<String>,
    pub name: String,
    pub fields: Map<String, Value>,
    pub project_id: Option<String>,
}

fn record(row: AccountRow) -> AccountRecord {
    AccountRecord {
        level: level_of(row.project_id.as_deref()),
        id: row.id,
        name: row.name,
        kind: row.kind,
        fields: row.fields,
        project_id: row.project_id,
        identity: None,
    }
}

/// Definitions as sign-in and the vault see them.
struct Kinds {
    host: Arc<dyn AccountHost>,
    uses: Option<Arc<PlatformUses>>,
    providers: Providers,
    plain: Arc<StaticProvider>,
}

impl Kinds {
    /// The definition's scopes plus those of the extensions enabled at this level.
    fn with_uses(&self, kind: &Arc<Value>, project_id: Option<&str>) -> Arc<Value> {
        match &self.uses {
            Some(uses) => with_scope_union(kind, &uses.uses_for(project_id)),
            None => kind.clone(),
        }
    }

    fn of_row(&self, row: &AccountRow) -> Option<AccountDefinition> {
        let definitions = self.host.definitions();
        let mut found = definition_of(&definitions, row)?.clone();
        found.kind = self.with_uses(&found.kind, row.project_id.as_deref());
        Some(found)
    }
}

impl Definitions for Kinds {
    fn kind(&self, row: &AccountRow) -> Option<Arc<Value>> {
        self.of_row(row).map(|definition| definition.kind)
    }

    fn credentials(&self, row: &AccountRow) -> Option<Arc<CredentialCode>> {
        self.of_row(row)?.credentials
    }

    fn provider(&self, kind: &Value) -> Arc<dyn CredentialProvider> {
        let provider = &kind["provider"];
        if provider == "extension" {
            self.providers.extension.clone()
        } else if provider["type"] == "oauth2" {
            self.providers.oauth2.clone()
        } else {
            self.plain.clone()
        }
    }
}

/// Kinds are unique across the built-in and user extensions.
fn assert_unique_kinds(definitions: &[AccountDefinition]) -> Result<(), String> {
    let mut seen = HashSet::new();
    let user = definitions.iter().filter(|d| d.project_id.is_none());
    for definition in user {
        let kind = definition.name();
        if !seen.insert(kind) {
            return Err(format!(
                "Account kind '{kind}' is defined by both 'extensions' and 'extensions'."
            ));
        }
    }
    Ok(())
}

pub struct AccountsDeps {
    pub db: Db,
    pub key: MasterKey,
    pub host: Arc<dyn AccountHost>,
    pub providers: Providers,
    /// Absent: definitions are used as declared.
    pub uses: Option<Arc<PlatformUses>>,
    pub clock: Clock,
    /// Off with `NERVE_OAUTH_REFRESH=off`.
    pub oauth_refresh: bool,
    pub effects: Arc<dyn AccountEffects>,
}

pub struct AccountsService {
    db: Db,
    kinds: Arc<Kinds>,
    pub vault: CredentialVault,
    clock: Clock,
}

impl AccountsService {
    pub fn new(deps: AccountsDeps) -> Result<AccountsService, String> {
        let AccountsDeps {
            db,
            key,
            host,
            providers,
            uses,
            clock,
            oauth_refresh,
            effects,
        } = deps;
        assert_unique_kinds(&host.definitions())?;
        let kinds = Arc::new(Kinds {
            host,
            uses,
            providers,
            plain: Arc::new(StaticProvider),
        });
        let vault = CredentialVault::new(
            db.clone(),
            key,
            kinds.clone(),
            clock.clone(),
            oauth_refresh,
            effects,
        );
        Ok(AccountsService {
            db,
            kinds,
            vault,
            clock,
        })
    }

    async fn job<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Connection) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, AccountError> {
        let done = self
            .db
            .call(move |session| Ok::<_, VaultError>(work(session.conn())?));
        Ok(done.await?)
    }

    async fn get(&self, id: &str) -> Result<Option<AccountRow>, AccountError> {
        let id = id.to_owned();
        self.job(move |db| repository::get(db, &id)).await
    }

    async fn row(&self, kind: &str, id: &str) -> Result<AccountRow, AccountError> {
        let row = self.get(id).await?.filter(|row| row.kind == kind);
        row.ok_or_else(|| {
            let message = format!("Account '{id}' does not exist.");
            rejected(404, "ACCOUNT_NOT_FOUND", message)
        })
    }

    fn now_iso(&self) -> String {
        date::to_iso_string((self.clock)()).unwrap_or_default()
    }

    /// Re-reads which extensions are enabled, before a read that depends on it.
    async fn fresh(&self) -> Result<(), AccountError> {
        if let Some(uses) = &self.kinds.uses {
            let refreshed = uses.refresh().await;
            refreshed.map_err(|message| rejected(500, "INTERNAL_ERROR", message))?;
        }
        Ok(())
    }

    /// The definition of a kind that may hold accounts at `project_id`.
    fn definition(
        &self,
        kind: &str,
        project_id: Option<&str>,
    ) -> Result<AccountDefinition, AccountError> {
        let definitions = self.kinds.host.definitions();
        let mut candidates = definitions.iter().filter(|d| d.name() == kind).peekable();
        let Some(first) = candidates.peek().copied() else {
            let message = format!("No extension defines the account kind '{kind}'.");
            return Err(rejected(404, "ACCOUNT_KIND_NOT_FOUND", message));
        };
        let Some(found) = candidates.find(|d| d.allows_level(project_id)) else {
            let label = first.label();
            let message = match first.project_id {
                None => format!("The {label} cannot be saved there."),
                Some(_) => format!(
                    "The {label} is defined by a project; its accounts belong to that project."
                ),
            };
            return Err(rejected(400, "ACCOUNT_LEVEL_NOT_ALLOWED", message));
        };
        let mut found = found.clone();
        found.kind = self.kinds.with_uses(&found.kind, project_id);
        Ok(found)
    }

    async fn check_project(&self, project_id: Option<&str>) -> Result<(), AccountError> {
        match project_id {
            Some(id) if !self.kinds.host.project_exists(id).await => {
                let message = format!("Project '{id}' does not exist.");
                Err(rejected(404, "PROJECT_NOT_FOUND", message))
            }
            _ => Ok(()),
        }
    }

    /// The account with the kind `definition` and the code of the row's definition.
    fn provider_account(&self, row: &AccountRow, kind: Arc<Value>) -> ProviderAccount {
        ProviderAccount {
            id: row.id.clone(),
            kind,
            fields: row.fields.clone(),
            credentials: self.kinds.credentials(row),
        }
    }

    /// The kinds the registered extensions define, one per kind name.
    pub fn kinds(&self) -> Vec<Arc<Value>> {
        let mut seen = HashSet::new();
        let definitions = self.kinds.host.definitions().into_iter();
        definitions
            .filter(|definition| seen.insert(definition.name().to_owned()))
            .map(|definition| definition.kind)
            .collect()
    }

    /// What a project sees, or a scope without one.
    pub fn reader(&self, project_id: Option<&str>) -> AccountsReader<'_> {
        AccountsReader {
            service: self,
            project_id: project_id.map(str::to_owned),
            all: false,
        }
    }

    /// Every account whatever its level, for the Accounts page and account tests.
    pub fn all(&self) -> AccountsReader<'_> {
        AccountsReader {
            service: self,
            project_id: None,
            all: true,
        }
    }

    /// Every account, or those a project sees.
    pub async fn views(&self, project_id: Option<&str>) -> Result<Vec<AccountView>, AccountError> {
        self.fresh().await?;
        let project_id = project_id.filter(|id| !id.is_empty()).map(str::to_owned);
        let rows = self
            .job(move |db| match project_id {
                Some(project) => repository::list_visible(db, Some(&project), None),
                None => repository::list(db),
            })
            .await?;
        let mut views = Vec::with_capacity(rows.len());
        for row in rows {
            views.push(self.view_of(row).await);
        }
        Ok(views)
    }

    pub async fn view(&self, kind: &str, id: &str) -> Result<Option<AccountView>, AccountError> {
        self.fresh().await?;
        match self.get(id).await?.filter(|row| row.kind == kind) {
            Some(row) => Ok(Some(self.view_of(row).await)),
            None => Ok(None),
        }
    }

    async fn view_of(&self, row: AccountRow) -> AccountView {
        let VaultState { state, error } = self.vault.state_of(&row).await;
        let error = if state == AccountState::Unavailable {
            let extension = match self.kinds.host.extension_of_kind(&row.kind) {
                Some(name) => format!("the {name} extension"),
                None => "an extension".into(),
            };
            Some(format!(
                "Defined by {extension} that is off or gone; the account comes back with it."
            ))
        } else {
            error.filter(|error| !error.is_empty())
        };
        AccountView {
            level: level_of(row.project_id.as_deref()),
            kind: row.kind,
            id: row.id,
            name: row.name,
            fields: row.fields,
            project_id: row.project_id,
            state: state.name(),
            error,
        }
    }

    /// `validateAccountInput`: only the kind's fields, blank values dropped, normalized.
    fn check_input(
        &self,
        kind: &Value,
        name: &str,
        given: &Map<String, Value>,
    ) -> Result<(String, Map<String, Value>), String> {
        let name = text::trim(name);
        if name.is_empty() {
            return Err("Enter an account name.".into());
        }
        if utf16::len(name) > 128 {
            return Err("The account name is too long.".into());
        }
        let mut fields = Map::new();
        for (key, value) in given {
            let field = kind["fields"].get(key).filter(|_| key != "name");
            let Some(field) = field else {
                let label = kind["label"].as_str().unwrap_or_default();
                return Err(format!("{label} has no field '{key}'."));
            };
            if value.is_null() || value == "" {
                continue;
            }
            let checked = self.kinds.host.validate_field(field, value);
            let mut checked = checked.map_err(|message| {
                let label = field["label"].as_str().unwrap_or_default();
                format!("{label}: {message}")
            })?;
            if checked == "" {
                continue;
            }
            // Account URLs are origins that templates extend (`{siteUrl}/rest/...`).
            if field["type"] == "string"
                && field["format"] == "url"
                && let Some(url) = checked.as_str()
            {
                checked = url.trim_end_matches('/').into();
            }
            fields.insert(key.clone(), checked);
        }
        Ok((name.to_owned(), fields))
    }

    /// Creates the account (no `id`), or updates the name and fields of an existing one;
    /// its level changes only through `move_to`.
    pub async fn save(&self, input: SaveAccount) -> Result<AccountRecord, AccountError> {
        let existing = match input.id.as_deref().filter(|id| !id.is_empty()) {
            Some(id) => Some(self.row(&input.kind, id).await?),
            None => None,
        };
        let project_id = match &existing {
            Some(row) => row.project_id.clone(),
            None => input.project_id.clone(),
        };
        self.check_project(project_id.as_deref()).await?;
        let definition = self.definition(&input.kind, project_id.as_deref())?;
        let (name, fields) = self
            .check_input(&definition.kind, &input.name, &input.fields)
            .map_err(|message| rejected(400, "ACCOUNT_INVALID", message))?;
        let now = self.now_iso();
        if let Some(mut row) = existing {
            (row.name, row.fields) = (name, fields);
            let (id, name, fields) = (row.id.clone(), row.name.clone(), row.fields.clone());
            self.job(move |db| repository::update_details(db, &id, &name, &fields, &now))
                .await?;
            return Ok(record(row));
        }
        let account = NewAccount {
            id: uuid::Uuid::new_v4().to_string(),
            kind: input.kind,
            project_id,
            name,
            fields,
            status: Some(AccountStatus::NeedsSignIn),
            created_at: now.clone(),
            updated_at: now,
            ..NewAccount::default()
        };
        self.insert(account).await
    }

    async fn insert(&self, account: NewAccount) -> Result<AccountRecord, AccountError> {
        let created = AccountRecord {
            id: account.id.clone(),
            name: account.name.clone(),
            kind: account.kind.clone(),
            fields: account.fields.clone(),
            level: level_of(account.project_id.as_deref()),
            project_id: account.project_id.clone(),
            identity: None,
        };
        self.job(move |db| repository::insert(db, &account)).await?;
        Ok(created)
    }

    /// Stores typed-in secrets by name (names left out keep their value) and lets the
    /// kind's provider act on them.
    pub async fn set_secrets(
        &self,
        kind: &str,
        id: &str,
        secrets: BTreeMap<String, String>,
    ) -> Result<(), AccountError> {
        let row = self.row(kind, id).await?;
        let definition = self.definition(kind, row.project_id.as_deref())?;
        let known = secret_fields(&definition.kind);
        let unknown = secrets
            .keys()
            .find(|name| !known.iter().any(|(known, _)| known == *name));
        if let Some(name) = unknown {
            let message = format!("{} has no secret '{name}'.", definition.label());
            return Err(rejected(400, "ACCOUNT_INVALID", message));
        }
        let account = self.provider_account(&row, definition.kind);
        self.vault.save_secrets(&account, secrets).await?;
        Ok(())
    }

    /// Moves the account to `project_id`, keeping its credential.
    pub async fn move_to(
        &self,
        kind: &str,
        id: &str,
        project_id: Option<&str>,
    ) -> Result<(), AccountError> {
        self.row(kind, id).await?;
        self.check_project(project_id).await?;
        self.definition(kind, project_id)?;
        let (id, project, now) = (id.to_owned(), project_id.map(str::to_owned), self.now_iso());
        self.job(move |db| repository::move_to(db, &id, project.as_deref(), &now))
            .await
    }

    /// Copies the account into `project_id` with its credential, under a new id.
    pub async fn duplicate(
        &self,
        kind: &str,
        id: &str,
        project_id: Option<&str>,
        name: Option<&str>,
    ) -> Result<AccountRecord, AccountError> {
        let row = self.row(kind, id).await?;
        self.check_project(project_id).await?;
        self.definition(kind, project_id)?;
        let copy_id = uuid::Uuid::new_v4().to_string();
        let sealed = self.vault.reseal(id, &copy_id).await?;
        let now = self.now_iso();
        let name = name.map_or_else(|| format!("{} (copy)", row.name), str::to_owned);
        let mut copy = NewAccount {
            id: copy_id,
            kind: kind.to_owned(),
            project_id: project_id.map(str::to_owned),
            name: utf16::truncate(&name, 128).to_owned(),
            fields: row.fields,
            status: Some(AccountStatus::NeedsSignIn),
            created_at: now.clone(),
            updated_at: now,
            ..NewAccount::default()
        };
        if let Some(sealed) = sealed {
            copy.credential = Some(sealed.credential);
            copy.status = Some(sealed.status);
            copy.expires_at = sealed.expires_at;
        }
        self.insert(copy).await
    }

    /// What the sign-in service needs: the account's name and what to run. The login fails
    /// with the provider's message when it ends without a credential.
    pub async fn sign_in_flow(
        self: &Arc<Self>,
        kind: &str,
        id: &str,
    ) -> Result<SignInFlow, AccountError> {
        let row = self.row(kind, id).await?;
        let definition = self.definition(kind, row.project_id.as_deref())?;
        let provider = &definition.kind["provider"];
        if provider.is_null() {
            let message = format!(
                "{} has no sign-in: add its secrets instead.",
                definition.label()
            );
            return Err(rejected(400, "ACCOUNT_SIGN_IN_UNSUPPORTED", message));
        }
        Ok(SignInFlow {
            service: self.clone(),
            row,
        })
    }

    /// Forgets the stored credential; the account then needs sign-in.
    pub async fn clear_credentials(&self, kind: &str, id: &str) -> Result<(), AccountError> {
        self.row(kind, id).await?;
        self.vault.clear(id).await?;
        Ok(())
    }

    /// Revokes (best effort) and removes the account; false when it did not exist.
    pub async fn delete(&self, kind: &str, id: &str) -> Result<bool, AccountError> {
        let Some(row) = self.get(id).await?.filter(|row| row.kind == kind) else {
            return Ok(false);
        };
        if let Some(definition) = self.kinds.of_row(&row) {
            let account = self.provider_account(&row, definition.kind);
            self.vault.revoke(&account).await;
        }
        let id = id.to_owned();
        self.job(move |db| repository::delete(db, &id)).await?;
        Ok(true)
    }
}

/// One account's sign-in.
pub struct SignInFlow {
    service: Arc<AccountsService>,
    row: AccountRow,
}

impl SignInFlow {
    pub fn account_name(&self) -> &str {
        &self.row.name
    }

    /// The `login` of `SignInService::start`.
    pub fn login(self, interaction: SignInInteraction) -> PortFuture<'static, Result<(), String>> {
        Box::pin(async move {
            let SignInFlow { service, row } = self;
            // The scopes asked for are the definition's and those of the extensions enabled now.
            service.fresh().await.map_err(|error| error.to_string())?;
            let definition = service
                .definition(&row.kind, row.project_id.as_deref())
                .map_err(|error| error.to_string())?;
            let account = service.provider_account(&row, definition.kind);
            let outcome = service.vault.sign_in(&account, interaction).await;
            match outcome.map_err(|error| error.to_string())? {
                Outcome::Ready(_) => Ok(()),
                Outcome::NeedsSignIn(message) | Outcome::Failed(message) => {
                    Err(message.unwrap_or_else(|| "Sign-in did not complete.".into()))
                }
            }
        })
    }
}

/// What a scope may read: its accounts and what the vault does with their credentials.
pub struct AccountsReader<'a> {
    service: &'a AccountsService,
    project_id: Option<String>,
    all: bool,
}

impl AccountsReader<'_> {
    async fn find(
        &self,
        kind: &str,
        id: &str,
        user_level_only: bool,
    ) -> Result<Option<AccountRow>, AccountError> {
        let row = self.service.get(id).await?;
        let project = self.project_id.as_deref();
        Ok(row.filter(|row| {
            row.kind == kind && (self.all || visible_to(row, project, user_level_only))
        }))
    }

    /// The definitions of a platform this scope may use.
    pub fn platform_kinds(&self, platform: &str) -> Vec<Arc<Value>> {
        let definitions = self.service.kinds.host.definitions().into_iter();
        definitions
            .filter(|d| {
                d.kind["platform"] == platform
                    && (self.all || d.project_id.is_none() || d.project_id == self.project_id)
            })
            .map(|d| d.kind)
            .collect()
    }

    /// `user_level_only`: the selection came from user scope.
    pub async fn get(
        &self,
        kind: &str,
        id: &str,
        user_level_only: bool,
    ) -> Result<Option<AccountRecord>, AccountError> {
        let Some(row) = self.find(kind, id, user_level_only).await? else {
            return Ok(None);
        };
        let identity = self.service.vault.identity_of(&row).await;
        Ok(Some(AccountRecord {
            identity,
            ..record(row)
        }))
    }

    pub async fn list(&self, kind: &str) -> Result<Vec<AccountRecord>, AccountError> {
        let (all, project, kind) = (self.all, self.project_id.clone(), kind.to_owned());
        let rows = self
            .service
            .job(move |db| {
                if all {
                    let mut rows = repository::list(db)?;
                    rows.retain(|row| row.kind == kind);
                    Ok(rows)
                } else {
                    repository::list_visible(db, project.as_deref(), Some(&kind))
                }
            })
            .await?;
        Ok(rows.into_iter().map(record).collect())
    }

    async fn state_and_error(&self, kind: &str, id: &str) -> Result<VaultState, AccountError> {
        self.service.fresh().await?;
        Ok(match self.find(kind, id, false).await? {
            Some(row) => self.service.vault.state_of(&row).await,
            None => VaultState {
                state: AccountState::NeedsSignIn,
                error: None,
            },
        })
    }

    pub async fn state(&self, kind: &str, id: &str) -> Result<AccountState, AccountError> {
        Ok(self.state_and_error(kind, id).await?.state)
    }

    /// Why the account is not ready, when its state says.
    pub async fn problem(&self, kind: &str, id: &str) -> Result<Option<String>, AccountError> {
        Ok(self.state_and_error(kind, id).await?.error)
    }

    /// Host only: headers and query parameters for one hop to an allowed credential origin.
    pub async fn apply(
        &self,
        kind: &str,
        id: &str,
        request: &ApplyRequest,
    ) -> Result<Result<Applied, AccountState>, AccountError> {
        self.service.fresh().await?;
        let Some(row) = self.find(kind, id, false).await? else {
            return Ok(Err(AccountState::NeedsSignIn));
        };
        let Some(definition) = self.service.kinds.of_row(&row) else {
            return Ok(Err(AccountState::Unavailable));
        };
        let account = self.service.provider_account(&row, definition.kind);
        let applied = self.service.vault.apply(&account, request).await?;
        Ok(applied.map_err(|problem| problem.state))
    }

    /// A request that began at `started_at` was answered 401: true when there is a newer
    /// access token to retry with.
    pub async fn refresh_after_rejection(
        &self,
        kind: &str,
        id: &str,
        started_at: i64,
    ) -> Result<bool, AccountError> {
        self.service.fresh().await?;
        let Some(row) = self.find(kind, id, false).await? else {
            return Ok(false);
        };
        let Some(definition) = self.service.kinds.of_row(&row) else {
            return Ok(false);
        };
        let account = self.service.provider_account(&row, definition.kind);
        let vault = &self.service.vault;
        Ok(vault.refresh_after_rejection(&account, started_at).await?)
    }

    /// Marks the account used (an account test).
    pub async fn touch(&self, kind: &str, id: &str) -> Result<(), AccountError> {
        if self.find(kind, id, false).await?.is_some() {
            self.service.vault.touch(id);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/service.rs"]
mod tests;
