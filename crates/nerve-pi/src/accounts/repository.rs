//! The `account` table, for jobs on the storage thread. A `project_id` of NULL is a
//! user-level account. Port of `conversation-core/src/storage/account.repository.ts`; the
//! SQL is the released SQL.

use rusqlite::{Connection, OptionalExtension, Params, Row, params};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountStatus {
    Ready,
    NeedsSignIn,
    Failed,
}

impl AccountStatus {
    pub fn name(self) -> &'static str {
        match self {
            AccountStatus::Ready => "ready",
            AccountStatus::NeedsSignIn => "needs_sign_in",
            AccountStatus::Failed => "failed",
        }
    }
}

/// A row without its credential: only the vault reads that.
#[derive(Debug, Clone, PartialEq)]
pub struct AccountRow {
    pub id: String,
    pub kind: String,
    pub project_id: Option<String>,
    pub name: String,
    /// Non-secret field values.
    pub fields: Map<String, Value>,
    pub has_credential: bool,
    pub status: AccountStatus,
    pub expires_at: Option<String>,
    pub last_used_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default)]
pub struct NewAccount {
    pub id: String,
    pub kind: String,
    pub project_id: Option<String>,
    pub name: String,
    pub fields: Map<String, Value>,
    pub credential: Option<Vec<u8>>,
    /// `ready` with a credential and `needs_sign_in` without one, unless set.
    pub status: Option<AccountStatus>,
    pub expires_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Credential, status and expiry change together.
#[derive(Debug, Clone)]
pub struct CredentialWrite {
    pub credential: Option<Vec<u8>>,
    pub status: AccountStatus,
    pub expires_at: Option<String>,
    pub updated_at: String,
}

const COLUMNS: &str = "id, kind, project_id, name, fields, credential IS NOT NULL AS has_credential, status, expires_at, last_used_at, created_at, updated_at";

fn map(row: &Row<'_>) -> rusqlite::Result<AccountRow> {
    let fields: String = row.get(4)?;
    let fields = serde_json::from_str(&nerve_compat::json::replace_lone_surrogates(&fields))
        .map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(4, rusqlite::types::Type::Text, error.into())
        })?;
    let status: String = row.get(6)?;
    Ok(AccountRow {
        id: row.get(0)?,
        kind: row.get(1)?,
        project_id: row.get(2)?,
        name: row.get(3)?,
        fields,
        has_credential: row.get(5)?,
        status: match status.as_str() {
            "ready" => AccountStatus::Ready,
            "failed" => AccountStatus::Failed,
            _ => AccountStatus::NeedsSignIn,
        },
        expires_at: row.get(7)?,
        last_used_at: row.get(8)?,
        created_at: row.get(9)?,
        updated_at: row.get(10)?,
    })
}

fn rows(db: &Connection, sql: &str, params: impl Params) -> rusqlite::Result<Vec<AccountRow>> {
    let mut statement = db.prepare(sql)?;
    let rows = statement.query_map(params, map)?;
    rows.collect()
}

pub fn get(db: &Connection, id: &str) -> rusqlite::Result<Option<AccountRow>> {
    let sql = format!("SELECT {COLUMNS} FROM account WHERE id = ?");
    db.query_row(&sql, [id], map).optional()
}

/// Every account of every level.
pub fn list(db: &Connection) -> rusqlite::Result<Vec<AccountRow>> {
    let sql = format!("SELECT {COLUMNS} FROM account ORDER BY kind, name, id");
    rows(db, &sql, [])
}

/// The accounts a project sees: user-level ones and its own. Without a project, only the
/// user-level ones.
pub fn list_visible(
    db: &Connection,
    project_id: Option<&str>,
    kind: Option<&str>,
) -> rusqlite::Result<Vec<AccountRow>> {
    let sql = format!(
        "SELECT {COLUMNS} FROM account WHERE (project_id IS NULL OR project_id = ?) AND (? IS NULL OR kind = ?) ORDER BY kind, name, id"
    );
    rows(db, &sql, params![project_id, kind, kind])
}

pub fn insert(db: &Connection, account: &NewAccount) -> rusqlite::Result<()> {
    let status = account.status.unwrap_or(if account.credential.is_some() {
        AccountStatus::Ready
    } else {
        AccountStatus::NeedsSignIn
    });
    let fields = nerve_compat::json::stringify(&account.fields)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(error.into()))?;
    db.execute(
        "INSERT INTO account (id, kind, project_id, name, fields, credential, status, expires_at, last_used_at, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            account.id,
            account.kind,
            account.project_id,
            account.name,
            fields,
            account.credential,
            status.name(),
            account.expires_at,
            None::<String>,
            account.created_at,
            account.updated_at
        ],
    )?;
    Ok(())
}

/// The name and non-secret fields; the credential and level are untouched.
pub fn update_details(
    db: &Connection,
    id: &str,
    name: &str,
    fields: &Map<String, Value>,
    updated_at: &str,
) -> rusqlite::Result<()> {
    let fields = nerve_compat::json::stringify(fields)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(error.into()))?;
    db.execute(
        "UPDATE account SET name = ?, fields = ?, updated_at = ? WHERE id = ?",
        params![name, fields, updated_at, id],
    )?;
    Ok(())
}

/// Changes the level: a project, or `None` for user-level.
pub fn move_to(
    db: &Connection,
    id: &str,
    project_id: Option<&str>,
    updated_at: &str,
) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE account SET project_id = ?, updated_at = ? WHERE id = ?",
        params![project_id, updated_at, id],
    )?;
    Ok(())
}

pub fn read_credential(db: &Connection, id: &str) -> rusqlite::Result<Option<Vec<u8>>> {
    let sql = "SELECT credential FROM account WHERE id = ?";
    let row = db
        .query_row(sql, [id], |row| row.get::<_, Option<Vec<u8>>>(0))
        .optional()?;
    Ok(row.flatten())
}

pub fn write_credential(
    db: &Connection,
    id: &str,
    write: &CredentialWrite,
) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE account SET credential = ?, status = ?, expires_at = ?, updated_at = ? WHERE id = ?",
        params![
            write.credential,
            write.status.name(),
            write.expires_at,
            write.updated_at,
            id
        ],
    )?;
    Ok(())
}

pub fn touch(db: &Connection, id: &str, at: &str) -> rusqlite::Result<()> {
    let sql = "UPDATE account SET last_used_at = ? WHERE id = ?";
    db.execute(sql, params![at, id])?;
    Ok(())
}

pub fn delete(db: &Connection, id: &str) -> rusqlite::Result<()> {
    db.execute("DELETE FROM account WHERE id = ?", [id])?;
    Ok(())
}

/// What the refresh sweep looks at: ready, expiring before `expires_before` and used after
/// `used_after`. Whether a refresh token exists is in the credential.
pub fn refresh_candidates(
    db: &Connection,
    expires_before: &str,
    used_after: &str,
) -> rusqlite::Result<Vec<AccountRow>> {
    let sql = format!(
        "SELECT {COLUMNS} FROM account WHERE expires_at IS NOT NULL AND expires_at < ? AND last_used_at > ? AND status = 'ready' ORDER BY expires_at, id"
    );
    rows(db, &sql, [expires_before, used_after])
}
