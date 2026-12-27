//! Credentials in copies of a home: removing every OAuth sign-in from a copy, and copying
//! credentials into a test home without ever giving it a refresh token. Both refuse to
//! write into the real home or a home in use.

use crate::accounts::blob::{CredentialBlob, open_credential, seal_credential};
use nerve_compat::path::RealPath as _;
use nerve_compat::{json as compat_json, order};
use nerve_storage::db::open_read_only;
use nerve_storage::lock::HomeLock;
use nerve_storage::paths::user_home;
use nerve_storage::secrets::{MasterKey, SecretStore};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// pi needs a string here and sends it once the access token is about to expire. It is no
/// provider's token, so that request fails instead of rotating a real one.
pub const NO_REFRESH_TOKEN: &str = "nerve-qa-no-refresh-token-rerun-copy-secrets";

/// The files of `secrets/` that are kept; anything else can be a leftover of a crash that
/// holds an older store.
const KEPT_SECRET_FILES: [&str; 5] = [
    "master.key",
    "credentials.enc",
    "daemon-token",
    "devices.json",
    "vapid-keys.json",
];

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct HomeCopyError(pub String);

fn failed(error: impl std::fmt::Display) -> HomeCopyError {
    HomeCopyError(error.to_string())
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Removed {
    /// Providers that were signed in.
    pub providers: Vec<String>,
    /// Accounts that now need sign-in.
    pub accounts: Vec<String>,
    /// Accounts whose credential could not be opened; it is gone.
    pub unreadable: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Session {
    pub provider: String,
    /// Milliseconds since the epoch.
    pub expires: i64,
}

/// Names and expiry times, never values.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Copied {
    pub api_keys: Vec<String>,
    pub oauth: Vec<Session>,
    pub accounts: usize,
    /// Copied without provider state: these need sign-in.
    pub need_sign_in: usize,
    /// Project accounts whose project the target does not have.
    pub skipped_projects: usize,
    /// `config/providers.json`, without which the keys of custom providers are no use.
    pub provider_config: bool,
}

/// Replaces the target's `config/providers.json` with the source's; a different one is
/// kept beside it.
fn copy_provider_config(source: &Path, target: &Path) -> std::io::Result<bool> {
    let file = |home: &Path| home.join("config/providers.json");
    let config = match std::fs::read(file(source)) {
        Ok(config) => config,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    let to = file(target);
    if std::fs::read(&to).is_ok_and(|old| old != config) {
        std::fs::copy(&to, to.with_extension("json.bak"))?;
    }
    std::fs::create_dir_all(target.join("config"))?;
    std::fs::write(to, config)?;
    Ok(true)
}

fn database(home: &Path) -> PathBuf {
    home.join("data/nerve.sqlite")
}

/// The resolved home, unless it is `forbidden`.
fn writable(home: &Path, forbidden: &Path) -> Result<PathBuf, HomeCopyError> {
    let home = home.realpath().map_err(failed)?;
    if forbidden.realpath().is_ok_and(|real| real == home) {
        return Err(HomeCopyError(format!(
            "Refusing to change the real Nerve home {}.",
            home.display()
        )));
    }
    Ok(home)
}

fn has_accounts(db: &Connection) -> rusqlite::Result<bool> {
    let sql = "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'account'";
    let found = db.query_row(sql, [], |_| Ok(())).optional()?;
    Ok(found.is_some())
}

/// The blob without what a sign-in obtained, or `None` when nothing typed in remains.
fn without_state(mut blob: CredentialBlob) -> Option<CredentialBlob> {
    blob.state = None;
    blob.granted_scopes = None;
    blob.code_hash = None;
    blob.error = None;
    (!blob.secrets.is_empty()).then_some(blob)
}

/// Removes every OAuth sign-in from the copy at `home`. After an error the copy is not safe
/// to use.
pub async fn remove_oauth_sign_ins(home: &Path) -> Result<Removed, HomeCopyError> {
    remove_sign_ins(home, &user_home().join(".nerve")).await
}

async fn remove_sign_ins(home: &Path, forbidden: &Path) -> Result<Removed, HomeCopyError> {
    let home = writable(home, forbidden)?;
    let _lock = HomeLock::try_acquire(&home).map_err(failed)?;
    let mut removed = Removed::default();
    let secrets = SecretStore::new(&home);
    let database = database(&home);
    let db = database
        .exists()
        .then(|| Connection::open(&database))
        .transpose()
        .map_err(failed)?;
    let accounts = match &db {
        Some(db) => has_accounts(db).map_err(failed)?,
        None => false,
    };
    let sealed: Vec<(String, Vec<u8>)> = match &db {
        Some(db) if accounts => sealed_accounts(db).map_err(failed)?,
        _ => Vec::new(),
    };
    // Without the key nothing can be checked: refused before anything is written.
    let store = home.join("secrets/credentials.enc").exists();
    let key = if store || !sealed.is_empty() {
        let key = MasterKey::load(&home).await.map_err(failed)?;
        secrets.list().await.map_err(failed)?;
        Some(key)
    } else {
        None
    };

    if store {
        for name in secrets.list().await.map_err(failed)? {
            let provider = name
                .strip_prefix("provider:")
                .and_then(|rest| rest.strip_suffix(":oauth"));
            if let Some(provider) = provider {
                secrets.delete(&name).await.map_err(failed)?;
                removed.providers.push(provider.to_owned());
            }
        }
    }
    if let Ok(entries) = std::fs::read_dir(home.join("secrets")) {
        for entry in entries {
            let entry = entry.map_err(failed)?;
            let name = entry.file_name();
            if !KEPT_SECRET_FILES.iter().any(|kept| name == *kept) {
                let remove = if entry.file_type().map_err(failed)?.is_dir() {
                    std::fs::remove_dir_all(entry.path())
                } else {
                    std::fs::remove_file(entry.path())
                };
                remove.map_err(failed)?;
            }
        }
    }

    let Some(db) = db else {
        return Ok(removed);
    };
    let transaction = db.unchecked_transaction().map_err(failed)?;
    for (id, sealed) in &sealed {
        let Some(key) = &key else { break };
        let next = match open_credential(key, id, sealed) {
            Ok(blob) if blob.state.is_none() => continue,
            Ok(blob) => {
                removed.accounts.push(id.clone());
                without_state(blob)
                    .map(|blob| seal_credential(key, id, &blob))
                    .transpose()
                    .map_err(failed)?
            }
            Err(_) => {
                removed.unreadable.push(id.clone());
                None
            }
        };
        transaction
            .execute(
                "UPDATE account SET credential = ?, status = 'needs_sign_in', expires_at = NULL WHERE id = ?",
                params![next, id],
            )
            .map_err(failed)?;
    }
    transaction.commit().map_err(failed)?;
    // Old tokens stay, sealed under the copied key, in free pages and in the WAL.
    db.execute_batch("VACUUM").map_err(failed)?;
    let busy: i64 = db
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))
        .map_err(failed)?;
    if busy != 0 {
        return Err(HomeCopyError(
            "The database of the copy is in use; old tokens may remain.".into(),
        ));
    }
    db.close().map_err(|(_, error)| failed(error))?;
    Ok(removed)
}

fn sealed_accounts(db: &Connection) -> rusqlite::Result<Vec<(String, Vec<u8>)>> {
    let sql = "SELECT id, credential FROM account WHERE credential IS NOT NULL ORDER BY id";
    let mut statement = db.prepare(sql)?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    rows.collect()
}

/// An OAuth entry without its refresh token, and when it expires.
fn without_refresh_token(value: &str) -> Option<(String, i64)> {
    let mut parsed = compat_json::parse(value).ok()?;
    if parsed["type"] != "oauth" || !parsed["access"].is_string() {
        return None;
    }
    let expires = parsed["expires"].as_f64()? as i64;
    parsed["refresh"] = Value::from(NO_REFRESH_TOKEN);
    Some((compat_json::stringify(&parsed).ok()?, expires))
}

struct Account {
    id: String,
    kind: String,
    project_id: Option<String>,
    name: String,
    fields: String,
    credential: Option<Vec<u8>>,
    status: String,
    expires_at: Option<String>,
    last_used_at: Option<String>,
    created_at: String,
    updated_at: String,
}

fn source_accounts(home: &Path) -> Result<Vec<Account>, HomeCopyError> {
    if home.join("config/accounts.json").exists() {
        return Err(HomeCopyError(
            "The source home is older than the current layout: start it once with a current release, then rerun."
                .into(),
        ));
    }
    let database = database(home);
    if !database.exists() {
        return Ok(Vec::new());
    }
    let read = || -> rusqlite::Result<Vec<Account>> {
        let db = open_read_only(&database)
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(error.into()))?;
        if !has_accounts(&db)? {
            return Ok(Vec::new());
        }
        let mut statement = db.prepare(
            "SELECT id, kind, project_id, name, fields, credential, status, expires_at, last_used_at, created_at, updated_at FROM account ORDER BY created_at, id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(Account {
                id: row.get(0)?,
                kind: row.get(1)?,
                project_id: row.get(2)?,
                name: row.get(3)?,
                fields: row.get(4)?,
                credential: row.get(5)?,
                status: row.get(6)?,
                expires_at: row.get(7)?,
                last_used_at: row.get(8)?,
                created_at: row.get(9)?,
                updated_at: row.get(10)?,
            })
        })?;
        rows.collect()
    };
    read().map_err(failed)
}

/// The OAuth sign-ins of a home with their expiry, by provider. Never a token.
pub async fn oauth_sessions(home: &Path) -> Result<Vec<Session>, HomeCopyError> {
    let secrets = SecretStore::new(home);
    let mut sessions = Vec::new();
    for name in secrets.list().await.map_err(failed)? {
        let provider = name
            .strip_prefix("provider:")
            .and_then(|rest| rest.strip_suffix(":oauth"))
            .filter(|provider| !provider.is_empty());
        let Some(provider) = provider else { continue };
        let value = secrets.get(&name).await.map_err(failed)?;
        if let Some((_, expires)) = value.as_deref().and_then(without_refresh_token) {
            sessions.push(Session {
                provider: provider.to_owned(),
                expires,
            });
        }
    }
    sessions.sort_by(|a, b| order::locale_compare(&a.provider, &b.provider));
    Ok(sessions)
}

/// Copies provider API keys and accounts (typed-in secrets only) from `source` into
/// `target`, merged over what the target has. With `access_tokens`, OAuth sign-ins are
/// copied too, with the access token and a placeholder for the refresh token. The source is
/// only read.
pub async fn copy_credentials(
    source: &Path,
    target: &Path,
    access_tokens: bool,
) -> Result<Copied, HomeCopyError> {
    copy_into(source, target, access_tokens, &user_home().join(".nerve")).await
}

/// Copies the API key of one provider from `source` into `target` and nothing else. The
/// source is only read.
pub async fn copy_api_key(
    source: &Path,
    target: &Path,
    provider: &str,
) -> Result<(), HomeCopyError> {
    copy_key_into(source, target, provider, &user_home().join(".nerve")).await
}

async fn copy_key_into(
    source: &Path,
    target: &Path,
    provider: &str,
    forbidden: &Path,
) -> Result<(), HomeCopyError> {
    let source = source.realpath().map_err(failed)?;
    let target = writable(target, forbidden)?;
    if source == target {
        return Err(HomeCopyError(
            "The source and target are the same home.".into(),
        ));
    }
    let _lock = HomeLock::try_acquire(&target).map_err(failed)?;
    // The source key must exist; it is never created.
    MasterKey::load(&source).await.map_err(failed)?;
    let name = format!("provider:{provider}:apiKey");
    let value = SecretStore::new(&source).get(&name).await.map_err(failed)?;
    let value = value.ok_or_else(|| {
        HomeCopyError(format!(
            "{} has no API key for {provider}.",
            source.display()
        ))
    })?;
    let secrets = SecretStore::new(&target);
    secrets.initialize().await.map_err(failed)?;
    secrets.set(&name, &value).await.map_err(failed)
}

async fn copy_into(
    source: &Path,
    target: &Path,
    access_tokens: bool,
    forbidden: &Path,
) -> Result<Copied, HomeCopyError> {
    let source = source.realpath().map_err(failed)?;
    let target = writable(target, forbidden)?;
    if source == target {
        return Err(HomeCopyError(
            "The source and target are the same home.".into(),
        ));
    }
    let _lock = HomeLock::try_acquire(&target).map_err(failed)?;
    // The source key must exist; it is never created.
    let source_key = MasterKey::load(&source).await.map_err(failed)?;
    let source_secrets = SecretStore::new(&source);
    let accounts = source_accounts(&source)?;
    let mut copied = Copied::default();
    let mut entries = Vec::new();
    for name in source_secrets.list().await.map_err(failed)? {
        let Some(rest) = name.strip_prefix("provider:") else {
            continue;
        };
        let Some(value) = source_secrets.get(&name).await.map_err(failed)? else {
            continue;
        };
        if let Some(provider) = rest.strip_suffix(":apiKey") {
            if !provider.is_empty() && !provider.starts_with("account:") {
                copied.api_keys.push(name.clone());
                entries.push((name, value));
            }
        } else if let Some(provider) = rest.strip_suffix(":oauth")
            && access_tokens
            && let Some((value, expires)) = without_refresh_token(&value)
        {
            copied.oauth.push(Session {
                provider: provider.to_owned(),
                expires,
            });
            entries.push((name, value));
        }
    }
    copied
        .oauth
        .sort_by(|a, b| order::locale_compare(&a.provider, &b.provider));

    let target_secrets = SecretStore::new(&target);
    target_secrets.initialize().await.map_err(failed)?;
    if !accounts.is_empty() {
        let target_key = MasterKey::load(&target).await.map_err(failed)?;
        write_accounts(&target, accounts, &source_key, &target_key, &mut copied)?;
    }
    for (name, value) in entries {
        target_secrets.set(&name, &value).await.map_err(failed)?;
    }
    copied.provider_config = copy_provider_config(&source, &target).map_err(failed)?;
    Ok(copied)
}

fn write_accounts(
    target: &Path,
    accounts: Vec<Account>,
    source_key: &MasterKey,
    target_key: &MasterKey,
    copied: &mut Copied,
) -> Result<(), HomeCopyError> {
    let database = database(target);
    if !database.exists() {
        return Err(HomeCopyError(
            "The target home has no database: start it once, stop it, and rerun.".into(),
        ));
    }
    let db = Connection::open(database).map_err(failed)?;
    if !has_accounts(&db).map_err(failed)? {
        return Err(HomeCopyError(
            "The target database is older than the current one: start it once, stop it, and rerun."
                .into(),
        ));
    }
    let transaction = db.unchecked_transaction().map_err(failed)?;
    for mut account in accounts {
        if let Some(project) = &account.project_id {
            let sql = "SELECT 1 FROM project WHERE id = ?";
            let found = transaction
                .query_row(sql, [project], |_| Ok(()))
                .optional()
                .map_err(failed)?;
            if found.is_none() {
                copied.skipped_projects += 1;
                continue;
            }
        }
        if let Some(sealed) = account.credential.take() {
            let opened = open_credential(source_key, &account.id, &sealed).ok();
            let signed_in = opened.as_ref().is_none_or(|blob| blob.state.is_some());
            let blob = match opened {
                Some(blob) if signed_in => without_state(blob),
                // A failure the source last saw says nothing about the copy.
                opened => opened.map(|mut blob| {
                    blob.error = None;
                    blob
                }),
            };
            account.credential = blob
                .map(|blob| seal_credential(target_key, &account.id, &blob))
                .transpose()
                .map_err(failed)?;
            if signed_in {
                account.status = "needs_sign_in".into();
                account.expires_at = None;
                copied.need_sign_in += 1;
            }
        }
        transaction
            .execute(
                "INSERT OR REPLACE INTO account (id, kind, project_id, name, fields, credential, status, expires_at, last_used_at, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    account.id,
                    account.kind,
                    account.project_id,
                    account.name,
                    account.fields,
                    account.credential,
                    account.status,
                    account.expires_at,
                    account.last_used_at,
                    account.created_at,
                    account.updated_at
                ],
            )
            .map_err(failed)?;
        copied.accounts += 1;
    }
    transaction.commit().map_err(failed)
}

#[cfg(test)]
#[path = "tests/home_copy.rs"]
mod tests;
