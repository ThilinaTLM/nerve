//! The only reader and writer of `account.credential` and the only caller of the providers.
//! `status`, `expires_at` and `last_used_at` stay readable without opening the blob. Secrets
//! go to a provider and come back only as headers or query parameters for one hop.
//!
//! Port of `domains/accounts/credential-vault.ts`.

use super::blob::{BlobError, CredentialBlob, open_credential, seal_credential};
use super::provider::{
    Applied, ApplyRequest, CredentialCode, CredentialProvider, Outcome, ProviderAccount,
    ProviderError,
};
use super::repository::{self, AccountRow, AccountStatus, CredentialWrite};
use crate::effects::{AccountEffects, CredentialOwner};
use crate::signin::SignInInteraction;
use nerve_compat::date;
use nerve_storage::db::{Db, DbError};
use nerve_storage::secrets::MasterKey;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;

/// `last_used_at` is written at most this often per account.
const TOUCH_INTERVAL: i64 = 60_000;
/// A request refreshes a token that expires within this long.
const REFRESH_AHEAD: i64 = 60_000;
/// The sweep refreshes tokens that expire within this long ...
const SWEEP_EXPIRES_WITHIN: i64 = 10 * 60_000;
/// ... of accounts used within this long.
const SWEEP_USED_WITHIN: i64 = 30 * 24 * 60 * 60_000;
const UNREADABLE: &str = "The stored credential could not be read.";
const REFRESH_OFF: &str = "OAuth refresh is off (NERVE_OAUTH_REFRESH=off).";

/// What the vault asks about an account's kind.
pub trait Definitions: Send + Sync {
    /// The kind an account uses; `None` when its extension is gone or off.
    fn kind(&self, row: &AccountRow) -> Option<Arc<Value>>;
    /// The credential code of the extension that defines the kind.
    fn credentials(&self, _row: &AccountRow) -> Option<Arc<CredentialCode>> {
        None
    }
    fn provider(&self, kind: &Value) -> Arc<dyn CredentialProvider>;
}

/// Milliseconds since the epoch.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

#[derive(Debug, thiserror::Error)]
pub enum VaultError {
    #[error("Account not found: {0}")]
    NotFound(String),
    #[error(transparent)]
    Db(#[from] DbError),
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Blob(#[from] BlobError),
    #[error(transparent)]
    Provider(#[from] ProviderError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountState {
    Ready,
    NeedsSignIn,
    Failed,
    /// The kind is not defined.
    Unavailable,
    /// Refreshing failed for network reasons; the credential is unchanged.
    Unreachable,
}

impl AccountState {
    pub fn name(self) -> &'static str {
        match self {
            AccountState::Ready => "ready",
            AccountState::NeedsSignIn => "needs_sign_in",
            AccountState::Failed => "failed",
            AccountState::Unavailable => "unavailable",
            AccountState::Unreachable => "unreachable",
        }
    }
}

/// What an account can do right now, with the provider's message when it cannot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultState {
    pub state: AccountState,
    pub error: Option<String>,
}

fn state(state: AccountState) -> VaultState {
    VaultState { state, error: None }
}

fn because(state: AccountState, error: impl Into<String>) -> VaultState {
    VaultState {
        state,
        error: Some(error.into()),
    }
}

/// An account the refresh sweep could not keep ready.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshProblem {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub state: AccountState,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RefreshSweep {
    pub checked: usize,
    pub refreshed: usize,
    /// Found, but with nothing to refresh with.
    pub skipped: usize,
    /// Tried again at the next sweep.
    pub unreachable: usize,
    pub problems: Vec<RefreshProblem>,
}

enum Refreshed {
    Skipped,
    Done,
    Not(VaultState),
}

/// The result of a task that is never aborted.
async fn finish<T>(task: tokio::task::JoinHandle<T>) -> T {
    match task.await {
        Ok(result) => result,
        Err(error) => std::panic::resume_unwind(error.into_panic()),
    }
}

/// The sealed credential of a duplicate.
#[derive(Debug, Clone)]
pub struct Resealed {
    pub credential: Vec<u8>,
    pub status: AccountStatus,
    pub expires_at: Option<String>,
}

#[derive(Clone)]
pub struct CredentialVault {
    db: Db,
    key: MasterKey,
    definitions: Arc<dyn Definitions>,
    clock: Clock,
    locks: Arc<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>>,
    touched: Arc<Mutex<HashMap<String, i64>>>,
    /// When each credential was last refreshed, so a 401 retry reuses a newer token.
    refreshed_at: Arc<Mutex<HashMap<String, i64>>>,
    /// Off with `NERVE_OAUTH_REFRESH=off`: no provider's `refresh` is ever called.
    oauth_refresh: bool,
    pub(crate) effects: Arc<dyn AccountEffects>,
}

impl CredentialVault {
    pub fn new(
        db: Db,
        key: MasterKey,
        definitions: Arc<dyn Definitions>,
        clock: Clock,
        oauth_refresh: bool,
        effects: Arc<dyn AccountEffects>,
    ) -> CredentialVault {
        CredentialVault {
            db,
            key,
            definitions,
            clock,
            locks: Arc::default(),
            touched: Arc::default(),
            refreshed_at: Arc::default(),
            oauth_refresh,
            effects,
        }
    }

    fn iso(&self, ms: i64) -> String {
        date::to_iso_string(ms).unwrap_or_default()
    }

    fn now_iso(&self) -> String {
        self.iso((self.clock)())
    }

    /// Milliseconds until `expires_at`. An unreadable time never counts as expiring.
    fn remaining(&self, expires_at: &str) -> Option<i64> {
        date::parse(expires_at).map(|parsed| parsed.epoch_ms(0) - (self.clock)())
    }

    /// One operation per account at a time, in call order: writes and refreshes. One
    /// daemon runs per home, so an in-process lock is enough.
    pub async fn lock(&self, account_id: &str) -> tokio::sync::OwnedMutexGuard<()> {
        let lock = self
            .locks
            .lock()
            .unwrap()
            .entry(account_id.to_owned())
            .or_default()
            .clone();
        lock.lock_owned().await
    }

    pub async fn row(&self, id: &str) -> Result<Option<AccountRow>, VaultError> {
        let id = id.to_owned();
        self.db
            .call(move |session| Ok(repository::get(session.conn(), &id)?))
            .await
    }

    async fn existing(&self, id: &str) -> Result<AccountRow, VaultError> {
        self.row(id)
            .await?
            .ok_or_else(|| VaultError::NotFound(id.to_owned()))
    }

    async fn open(&self, id: &str) -> Result<Option<CredentialBlob>, VaultError> {
        let owned = id.to_owned();
        let sealed: Option<Vec<u8>> = self
            .db
            .call(move |session| {
                Ok::<_, VaultError>(repository::read_credential(session.conn(), &owned)?)
            })
            .await?;
        let blob = sealed.map(|sealed| open_credential(&self.key, id, &sealed));
        Ok(blob.transpose()?)
    }

    async fn write(&self, id: &str, write: CredentialWrite) -> Result<(), VaultError> {
        let id = id.to_owned();
        self.db
            .call(move |session| Ok(repository::write_credential(session.conn(), &id, &write)?))
            .await
    }

    async fn write_blob(
        &self,
        id: &str,
        blob: Option<&CredentialBlob>,
        status: AccountStatus,
        expires_at: Option<String>,
    ) -> Result<(), VaultError> {
        let credential = blob.map(|blob| seal_credential(&self.key, id, blob));
        let write = CredentialWrite {
            credential: credential.transpose()?,
            status,
            expires_at,
            updated_at: self.now_iso(),
        };
        self.write(id, write).await
    }

    /// Typed-in secrets (no code) are always covered.
    fn covered(
        provider: &dyn CredentialProvider,
        account: &ProviderAccount,
        blob: &CredentialBlob,
    ) -> bool {
        provider
            .code_hash(account)
            .is_none_or(|current| blob.code_hash.as_ref() == Some(&current))
    }

    fn account(&self, row: &AccountRow, kind: Arc<Value>) -> ProviderAccount {
        ProviderAccount {
            id: row.id.clone(),
            kind,
            fields: row.fields.clone(),
            credentials: self.definitions.credentials(row),
        }
    }

    /// What the provider reported about the account at sign-in.
    pub async fn identity_of(&self, row: &AccountRow) -> Option<BTreeMap<String, String>> {
        if row.status != AccountStatus::Ready || !row.has_credential {
            return None;
        }
        // Typed-in secrets report nothing.
        self.definitions
            .kind(row)
            .filter(|kind| !kind["provider"].is_null())?;
        self.open(&row.id).await.ok()??.identity
    }

    pub async fn state(&self, account_id: &str) -> Result<VaultState, VaultError> {
        Ok(match self.row(account_id).await? {
            Some(row) => self.state_of(&row).await,
            None => state(AccountState::NeedsSignIn),
        })
    }

    /// The stored status, with `Unavailable` and what only the credential can say applied.
    /// Availability never refreshes.
    pub async fn state_of(&self, row: &AccountRow) -> VaultState {
        let Some(kind) = self.definitions.kind(row) else {
            return state(AccountState::Unavailable);
        };
        if row.status == AccountStatus::NeedsSignIn {
            return state(AccountState::NeedsSignIn);
        }
        let provider = self.definitions.provider(&kind);
        let account = self.account(row, kind);
        let required = provider.required_scopes(&account);
        let expired = row
            .expires_at
            .as_deref()
            .and_then(|at| self.remaining(at))
            .is_some_and(|remaining| remaining <= 0);
        let ready = row.status == AccountStatus::Ready;
        if ready && required.is_empty() && !expired && provider.code_hash(&account).is_none() {
            return state(AccountState::Ready);
        }
        let Ok(blob) = self.open(&row.id).await else {
            return because(AccountState::Failed, UNREADABLE);
        };
        if row.status == AccountStatus::Failed {
            let error = blob.and_then(|blob| blob.error);
            return VaultState {
                state: AccountState::Failed,
                error: error.filter(|error| !error.is_empty()),
            };
        }
        let Some(blob) = blob else {
            return state(AccountState::NeedsSignIn);
        };
        if !Self::covered(&*provider, &account, &blob) {
            return because(
                AccountState::NeedsSignIn,
                "The extension's credential code changed. Sign in again.",
            );
        }
        if expired && !provider.can_refresh(&blob, &account) {
            return because(AccountState::NeedsSignIn, "The sign-in expired.");
        }
        let granted: HashSet<&String> = blob.granted_scopes.iter().flatten().collect();
        let missing: Vec<&str> = required
            .iter()
            .filter(|scope| !granted.contains(scope))
            .map(String::as_str)
            .collect();
        if !missing.is_empty() {
            return because(
                AccountState::NeedsSignIn,
                format!(
                    "The account needs to be signed in again for more permissions: {}.",
                    missing.join(", ")
                ),
            );
        }
        state(AccountState::Ready)
    }

    /// Saves typed-in secrets; names left out keep their value. A provider that signs in
    /// interactively keeps its tokens and only learns the secrets.
    pub async fn save_secrets(
        &self,
        account: &ProviderAccount,
        secrets: BTreeMap<String, String>,
    ) -> Result<(), VaultError> {
        let _guard = self.lock(&account.id).await;
        let row = self.existing(&account.id).await?;
        let blob = self.open(&row.id).await?;
        let mut merged = blob
            .as_ref()
            .map(|blob| blob.secrets.clone())
            .unwrap_or_default();
        merged.extend(secrets);
        let provider = self.definitions.provider(&account.kind);
        if provider.interactive() {
            let mut next = blob.unwrap_or_else(|| CredentialBlob::new(BTreeMap::new()));
            next.secrets = merged;
            return self
                .write_blob(&row.id, Some(&next), row.status, row.expires_at)
                .await;
        }
        let outcome = provider
            .sign_in(account, &merged, None)
            .await
            .unwrap_or_else(|error| Outcome::Failed(Some(error.to_string())));
        self.store(&row.id, merged, &outcome).await
    }

    /// Signs in with the user present. The lock is taken only for the write: requests keep
    /// using the old credential meanwhile.
    pub async fn sign_in(
        &self,
        account: &ProviderAccount,
        interaction: SignInInteraction,
    ) -> Result<Outcome, VaultError> {
        let row = self.existing(&account.id).await?;
        let secrets = self.open(&row.id).await?.map(|blob| blob.secrets);
        let secrets = secrets.unwrap_or_default();
        let provider = self.definitions.provider(&account.kind);
        let outcome = provider
            .sign_in(account, &secrets, Some(interaction))
            .await?;
        // A sign-in that ends without credentials leaves a working account alone.
        if !matches!(outcome, Outcome::Ready(_)) {
            return Ok(outcome);
        }
        {
            let _guard = self.lock(&account.id).await;
            self.existing(&account.id).await?;
            self.store(&account.id, secrets, &outcome).await?;
        }
        self.mark_refreshed(&account.id);
        Ok(outcome)
    }

    fn mark_refreshed(&self, id: &str) {
        let now = (self.clock)();
        self.refreshed_at.lock().unwrap().insert(id.to_owned(), now);
    }

    async fn store(
        &self,
        id: &str,
        secrets: BTreeMap<String, String>,
        outcome: &Outcome,
    ) -> Result<(), VaultError> {
        let mut blob = CredentialBlob::new(secrets);
        let mut expires_at = None;
        let status = match outcome {
            Outcome::Ready(ready) => {
                blob.state = ready.state.clone();
                blob.identity = ready.identity.clone();
                blob.granted_scopes = ready.granted_scopes.clone();
                blob.code_hash = ready.code_hash.clone();
                expires_at = ready.expires_at.clone();
                AccountStatus::Ready
            }
            Outcome::NeedsSignIn(message) => {
                blob.error = message.clone().filter(|message| !message.is_empty());
                AccountStatus::NeedsSignIn
            }
            Outcome::Failed(message) => {
                blob.error = message.clone().filter(|message| !message.is_empty());
                AccountStatus::Failed
            }
        };
        let empty = blob.secrets.is_empty() && blob.state.is_none() && blob.error.is_none();
        let blob = (!empty).then_some(&blob);
        self.write_blob(id, blob, status, expires_at).await
    }

    /// Forgets the credential.
    pub async fn clear(&self, account_id: &str) -> Result<(), VaultError> {
        let _guard = self.lock(account_id).await;
        self.write_blob(account_id, None, AccountStatus::NeedsSignIn, None)
            .await
    }

    /// The credential of `from` sealed for the new account `to`; `None` when nothing is
    /// stored.
    pub async fn reseal(&self, from: &str, to: &str) -> Result<Option<Resealed>, VaultError> {
        let _guard = self.lock(from).await;
        let row = self.existing(from).await?;
        let Some(blob) = self.open(from).await? else {
            return Ok(None);
        };
        Ok(Some(Resealed {
            credential: seal_credential(&self.key, to, &blob)?,
            status: row.status,
            expires_at: row.expires_at,
        }))
    }

    /// Revokes with the provider, best effort; the caller deletes the row.
    pub async fn revoke(&self, account: &ProviderAccount) {
        if let Ok(Some(_)) = self.row(&account.id).await
            && let Ok(Some(blob)) = self.open(&account.id).await
        {
            let provider = self.definitions.provider(&account.kind);
            provider.revoke(account, &blob).await;
        }
        self.touched.lock().unwrap().remove(&account.id);
        self.refreshed_at.lock().unwrap().remove(&account.id);
    }

    /// The caller holds the account's lock. The new credential, status and expiry are
    /// written in one statement before anything uses the token.
    async fn refresh_locked(
        &self,
        account: &ProviderAccount,
        blob: CredentialBlob,
        cancel: CancellationToken,
    ) -> Result<Refreshed, VaultError> {
        let provider = self.definitions.provider(&account.kind);
        let outcome = match provider.refresh(account, &blob, cancel).await {
            Ok(outcome) => outcome,
            // Not knowing is not a verdict: the stored credential stays.
            Err(error) => {
                let message = match error {
                    ProviderError::Transient(message) => message,
                    _ => "The credential could not be refreshed.".to_owned(),
                };
                return Ok(Refreshed::Not(because(AccountState::Unreachable, message)));
            }
        };
        let kept = CredentialBlob {
            state: None,
            ..blob.clone()
        };
        let (status, account_state, message) = match outcome {
            Outcome::Ready(ready) => {
                let mut next = CredentialBlob {
                    state: ready.state,
                    error: None,
                    ..blob
                };
                next.identity = ready.identity.or(next.identity);
                next.granted_scopes = ready.granted_scopes.or(next.granted_scopes);
                next.code_hash = ready.code_hash.or(next.code_hash);
                let granted: HashSet<&String> = next.granted_scopes.iter().flatten().collect();
                let missing = provider
                    .required_scopes(account)
                    .iter()
                    .any(|scope| !granted.contains(scope));
                if !missing {
                    self.write_blob(
                        &account.id,
                        Some(&next),
                        AccountStatus::Ready,
                        ready.expires_at,
                    )
                    .await?;
                    self.mark_refreshed(&account.id);
                    let owner = CredentialOwner::Account(&account.id);
                    self.effects.credential_refreshed(owner).await;
                    return Ok(Refreshed::Done);
                }
                let message = "The service granted fewer permissions than needed. Sign in again.";
                (
                    AccountStatus::NeedsSignIn,
                    AccountState::NeedsSignIn,
                    message.to_owned(),
                )
            }
            Outcome::NeedsSignIn(message) => (
                AccountStatus::NeedsSignIn,
                AccountState::NeedsSignIn,
                message.unwrap_or_else(|| "Sign in again.".to_owned()),
            ),
            Outcome::Failed(message) => (
                AccountStatus::Failed,
                AccountState::Failed,
                message.unwrap_or_else(|| "The credential does not work.".to_owned()),
            ),
        };
        let next = CredentialBlob {
            error: Some(message.clone()),
            ..kept
        };
        self.write_blob(&account.id, Some(&next), status, None)
            .await?;
        Ok(Refreshed::Not(because(account_state, message)))
    }

    /// The credential if it can be refreshed by the code that wrote it.
    async fn refreshable(
        &self,
        account: &ProviderAccount,
    ) -> Result<Option<CredentialBlob>, VaultError> {
        let provider = self.definitions.provider(&account.kind);
        Ok(self.open(&account.id).await?.filter(|blob| {
            provider.can_refresh(blob, account) && Self::covered(&*provider, account, blob)
        }))
    }

    /// Under the account's lock, refreshes unless another caller just did. Runs on its own
    /// task: a caller that gives up must not lose a rotated token before it is stored.
    async fn refresh_if_due(
        &self,
        account: &ProviderAccount,
        ahead: i64,
        cancel: CancellationToken,
    ) -> Result<Refreshed, VaultError> {
        let (vault, account) = (self.clone(), account.clone());
        finish(tokio::spawn(async move {
            vault.refresh_due_locked(&account, ahead, cancel).await
        }))
        .await
    }

    async fn refresh_due_locked(
        &self,
        account: &ProviderAccount,
        ahead: i64,
        cancel: CancellationToken,
    ) -> Result<Refreshed, VaultError> {
        let _guard = self.lock(&account.id).await;
        let row = self.row(&account.id).await?;
        let remaining = row
            .filter(|row| row.status == AccountStatus::Ready)
            .and_then(|row| self.remaining(row.expires_at.as_deref()?))
            .filter(|remaining| *remaining < ahead);
        let Some(remaining) = remaining else {
            return Ok(Refreshed::Skipped);
        };
        match self.refreshable(account).await? {
            // An unexpired token is still used.
            Some(_) if !self.oauth_refresh && remaining > 0 => Ok(Refreshed::Skipped),
            Some(_) if !self.oauth_refresh => Ok(Refreshed::Not(because(
                AccountState::Unreachable,
                REFRESH_OFF,
            ))),
            Some(blob) => self.refresh_locked(account, blob, cancel).await,
            None => Ok(Refreshed::Skipped),
        }
    }

    /// The headers and query parameters for one hop to an allowed credential origin, which
    /// the caller has checked. A token that expires within a minute is refreshed first.
    pub async fn apply(
        &self,
        account: &ProviderAccount,
        request: &ApplyRequest,
    ) -> Result<Result<Applied, VaultState>, VaultError> {
        let Some(mut row) = self.row(&account.id).await? else {
            return Ok(Err(state(AccountState::NeedsSignIn)));
        };
        let expiring = row
            .expires_at
            .as_deref()
            .and_then(|at| self.remaining(at))
            .is_some_and(|remaining| remaining < REFRESH_AHEAD);
        if expiring {
            let refreshed = self
                .refresh_if_due(account, REFRESH_AHEAD, CancellationToken::new())
                .await?;
            if let Refreshed::Not(problem) = refreshed {
                return Ok(Err(problem));
            }
            row = self.row(&account.id).await?.unwrap_or(row);
        }
        let stored = self.state_of(&row).await;
        if stored.state != AccountState::Ready {
            return Ok(Err(stored));
        }
        let blob = match self.open(&row.id).await {
            Ok(Some(blob)) => blob,
            Ok(None) => return Ok(Err(state(AccountState::NeedsSignIn))),
            Err(_) => return Ok(Err(because(AccountState::Failed, UNREADABLE))),
        };
        let provider = self.definitions.provider(&account.kind);
        Ok(match provider.apply(account, &blob, request).await {
            Ok(applied) => {
                self.touch(&account.id);
                Ok(applied)
            }
            Err(ProviderError::Unusable(_)) => Err(state(AccountState::NeedsSignIn)),
            Err(error) => Err(because(AccountState::Failed, error.to_string())),
        })
    }

    /// After a 401 to a request that began at `started_at`: true when the credential is
    /// newer than the request, so the caller can retry once.
    pub async fn refresh_after_rejection(
        &self,
        account: &ProviderAccount,
        started_at: i64,
    ) -> Result<bool, VaultError> {
        let (vault, account) = (self.clone(), account.clone());
        finish(tokio::spawn(async move {
            vault.refresh_rejected(&account, started_at).await
        }))
        .await
    }

    async fn refresh_rejected(
        &self,
        account: &ProviderAccount,
        started_at: i64,
    ) -> Result<bool, VaultError> {
        let _guard = self.lock(&account.id).await;
        let refreshed_at = self.refreshed_at.lock().unwrap().get(&account.id).copied();
        if refreshed_at.is_some_and(|at| at >= started_at) {
            return Ok(true);
        }
        let row = self.row(&account.id).await?;
        if !self.oauth_refresh || row.is_none_or(|row| row.status != AccountStatus::Ready) {
            return Ok(false);
        }
        Ok(match self.refreshable(account).await? {
            Some(blob) => matches!(
                self.refresh_locked(account, blob, CancellationToken::new())
                    .await?,
                Refreshed::Done
            ),
            None => false,
        })
    }

    /// The background sweep: ready accounts whose token expires within ten minutes and that
    /// were used within thirty days, one by one. It does not mark them used, or nothing
    /// would ever age out.
    pub async fn refresh_due(&self, cancel: CancellationToken) -> Result<RefreshSweep, VaultError> {
        if !self.oauth_refresh {
            return Ok(RefreshSweep::default());
        }
        let now = (self.clock)();
        let before = self.iso(now + SWEEP_EXPIRES_WITHIN);
        let after = self.iso(now - SWEEP_USED_WITHIN);
        let candidates: Vec<AccountRow> = self
            .db
            .call(move |session| {
                let found = repository::refresh_candidates(session.conn(), &before, &after)?;
                Ok::<_, VaultError>(found)
            })
            .await?;
        let mut sweep = RefreshSweep {
            checked: candidates.len(),
            ..RefreshSweep::default()
        };
        for row in candidates {
            if cancel.is_cancelled() {
                break;
            }
            let Some(kind) = self.definitions.kind(&row) else {
                sweep.skipped += 1;
                continue;
            };
            let account = self.account(&row, kind);
            let refreshed = self
                .refresh_if_due(&account, SWEEP_EXPIRES_WITHIN, cancel.clone())
                .await?;
            match refreshed {
                Refreshed::Skipped => sweep.skipped += 1,
                Refreshed::Done => sweep.refreshed += 1,
                Refreshed::Not(problem) if problem.state == AccountState::Unreachable => {
                    sweep.unreachable += 1;
                }
                Refreshed::Not(problem) => sweep.problems.push(RefreshProblem {
                    id: row.id,
                    kind: row.kind,
                    name: row.name,
                    state: problem.state,
                    error: problem.error,
                }),
            }
        }
        Ok(sweep)
    }

    /// Marks the account used (a credentialed request or a test), at most once a minute.
    pub fn touch(&self, account_id: &str) {
        let now = (self.clock)();
        {
            let mut touched = self.touched.lock().unwrap();
            if touched
                .get(account_id)
                .is_some_and(|last| now - last < TOUCH_INTERVAL)
            {
                return;
            }
            touched.insert(account_id.to_owned(), now);
        }
        let (id, at) = (account_id.to_owned(), self.iso(now));
        // Queued now, in call order; nothing waits for it.
        drop(self.db.call(move |session| {
            Ok::<_, VaultError>(repository::touch(session.conn(), &id, &at)?)
        }));
    }
}

#[cfg(test)]
#[path = "tests/vault.rs"]
mod tests;
