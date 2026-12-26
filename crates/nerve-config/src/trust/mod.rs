//! The user's approvals of files and servers: the `trusted_resource` rows, mirrored in memory so
//! that admission and capture checks never touch the database. Only this crate writes them.
//! Port of `trusted-resource.service.ts`, `trusted-resource.repository.ts` and `trusted-write.ts`.

mod digest;
mod write;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

use nerve_contracts::{
    ConfigurationReviewSnapshot, ExtensionGrantSnapshot, McpGrantSnapshot, TrustDecision,
    TrustState, TrustedResource, TrustedResourceKind, TrustedResourceStatus,
};
use nerve_storage::db::{Db, Session};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::{Value, json};

use crate::error::{ConfigError, Result};
use crate::fence::Counter;
use crate::schema;

pub use digest::{bytes_digest, state_of, to_trusted_digest};
pub use write::TrustCommit;

/// `(kind, project id, resource key)`, unique in the table.
type Key = (String, Option<String>, String);

/// A stored row, or why it cannot be read. An unreadable row never counts as approval.
type Entry = std::result::Result<TrustedResource, String>;

type Mirror = Arc<RwLock<BTreeMap<Key, (String, Entry)>>>;

fn wire<T: serde::Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(text)) => text,
        _ => String::new(),
    }
}

/// One spelling per path: on Windows `C:\a/b` and `C:\a\b` are the same file, and the
/// second is what `path.join` of Node stored. Keys that are no absolute path stay.
fn resource_key(key: &str) -> String {
    let path = Path::new(key);
    if cfg!(windows) && path.is_absolute() {
        let path: PathBuf = path.components().collect();
        return path.to_string_lossy().into_owned();
    }
    key.to_owned()
}

fn key(kind: TrustedResourceKind, project_id: Option<&str>, resource: &str) -> Key {
    (
        wire(&kind),
        project_id.map(str::to_owned),
        resource_key(resource),
    )
}

/// The `grants` a kind stores: its own snapshot for extensions and MCP servers, else the
/// review snapshot.
fn parse_grants(kind: TrustedResourceKind, grants: &Value) -> Result<Value> {
    if grants.is_null() {
        return Ok(Value::Null);
    }
    Ok(match kind {
        TrustedResourceKind::Extension => schema::normalize::<ExtensionGrantSnapshot>(grants)?,
        TrustedResourceKind::McpServer => schema::normalize::<McpGrantSnapshot>(grants)?,
        _ => schema::normalize::<ConfigurationReviewSnapshot>(grants)?,
    })
}

fn parse_row(raw: &Value) -> Result<TrustedResource> {
    let row: TrustedResource = schema::decode(raw)?;
    parse_grants(row.kind, &raw["grants"])?;
    Ok(row)
}

fn map_row(row: &Row<'_>) -> rusqlite::Result<(Key, String, Option<Entry>)> {
    let id: String = row.get("id")?;
    let kind: String = row.get("kind")?;
    let project_id: Option<String> = row.get("project_id")?;
    let resource_key: String = row.get("resource_key")?;
    let grants: Option<String> = row.get("grants")?;
    let mut raw = json!({
        "id": id,
        "kind": kind,
        "projectId": project_id,
        "resourceKey": resource_key,
        "name": row.get::<_, Option<String>>("name")?,
        "contentDigest": row.get::<_, String>("content_digest")?,
        "status": row.get::<_, String>("status")?,
        "grants": null,
        "createdAt": row.get::<_, String>("created_at")?,
        "updatedAt": row.get::<_, String>("updated_at")?,
    });
    if let Some(grants) = grants {
        raw["grants"] = nerve_compat::json::parse(&grants).unwrap_or(Value::String(grants));
    }
    let entry = match parse_row(&raw) {
        Ok(parsed) => Some(Ok(parsed)),
        Err(error) => {
            // A grant snapshot of an older shape cannot be read. The decision does not count:
            // the extension reads as never decided, and the next decision replaces the row.
            raw["grants"] = Value::Null;
            if kind == "extension" && parse_row(&raw).is_ok() {
                None
            } else {
                Some(Err(error.to_string()))
            }
        }
    };
    Ok(((kind, project_id, resource_key), id, entry))
}

fn select_row(connection: &Connection, key: &Key) -> rusqlite::Result<Option<(String, Entry)>> {
    let row = connection
        .query_row(
            "SELECT * FROM trusted_resource WHERE kind = ?1 AND project_id IS ?2 AND resource_key = ?3",
            params![key.0, key.1, key.2],
            map_row,
        )
        .optional()?;
    Ok(row.and_then(|(_, id, entry)| entry.map(|entry| (id, entry))))
}

fn readable(connection: &Connection, key: &Key) -> Result<Option<TrustedResource>> {
    match select_row(connection, key)? {
        None => Ok(None),
        Some((_, Ok(row))) => Ok(Some(row)),
        Some((_, Err(error))) => Err(ConfigError::Message(error)),
    }
}

/// Publishes the row of `key` as it is now to the memory mirror, when the job commits.
fn publish(
    session: &mut Session<'_>,
    mirror: &Mirror,
    generation: &Counter,
    key: Key,
) -> Result<()> {
    let row = select_row(session.conn(), &key)?;
    let mirror = mirror.clone();
    let generation = generation.clone();
    session.after_commit(move || {
        let mut rows = mirror.write().unwrap_or_else(PoisonError::into_inner);
        match row {
            Some(row) => rows.insert(key, row),
            None => rows.remove(&key),
        };
        drop(rows);
        generation.bump();
    });
    Ok(())
}

fn stored_grants(row: &TrustedResource) -> Result<Option<String>> {
    row.grants
        .as_ref()
        .map(nerve_compat::json::stringify)
        .transpose()
        .map_err(|error| ConfigError::msg(error.to_string()))
}

fn update_row(connection: &Connection, row: &TrustedResource) -> Result<()> {
    connection.execute(
        "UPDATE trusted_resource SET name = ?1, content_digest = ?2, status = ?3, grants = ?4, updated_at = ?5 WHERE id = ?6",
        params![
            row.name,
            row.content_digest,
            wire(&row.status),
            stored_grants(row)?,
            row.updated_at,
            row.id
        ],
    )?;
    Ok(())
}

fn replace_row(connection: &Connection, row: &TrustedResource) -> Result<()> {
    connection.execute(
        "DELETE FROM trusted_resource WHERE kind = ?1 AND project_id IS ?2 AND resource_key = ?3",
        params![wire(&row.kind), row.project_id, row.resource_key],
    )?;
    let grants = stored_grants(row)?;
    connection.execute(
        "INSERT INTO trusted_resource (id, kind, project_id, resource_key, name, content_digest, status, grants, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            row.id,
            wire(&row.kind),
            row.project_id,
            row.resource_key,
            row.name,
            row.content_digest,
            wire(&row.status),
            grants,
            row.created_at,
            row.updated_at
        ],
    )?;
    Ok(())
}

fn now_iso() -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or_default();
    nerve_compat::date::to_iso_string(millis).unwrap_or_default()
}

/// Cloning shares the mirror.
#[derive(Clone)]
pub struct TrustStore {
    db: Db,
    mirror: Mirror,
    generation: Counter,
}

impl TrustStore {
    /// Reads every row into memory. Call after the database is migrated.
    pub async fn load(db: Db) -> Result<Self> {
        let rows = db
            .call(|session| {
                let mut statement = session.conn().prepare("SELECT * FROM trusted_resource")?;
                let rows = statement
                    .query_map([], map_row)?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                Ok::<_, ConfigError>(rows)
            })
            .await?;
        let mirror = rows
            .into_iter()
            .filter_map(|(key, id, entry)| entry.map(|entry| (key, (id, entry))))
            .collect();
        Ok(Self {
            db,
            mirror: Arc::new(RwLock::new(mirror)),
            generation: Counter::default(),
        })
    }

    /// Raised by every decision, carried approval and deletion.
    pub fn generation(&self) -> &Counter {
        &self.generation
    }

    fn rows(&self) -> std::sync::RwLockReadGuard<'_, BTreeMap<Key, (String, Entry)>> {
        self.mirror.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// The decision for a resource.
    pub fn find(
        &self,
        kind: TrustedResourceKind,
        project_id: Option<&str>,
        resource_key: &str,
    ) -> Result<Option<TrustedResource>> {
        match self.rows().get(&key(kind, project_id, resource_key)) {
            None => Ok(None),
            Some((_, Ok(row))) => Ok(Some(row.clone())),
            Some((_, Err(error))) => Err(ConfigError::Message(error.clone())),
        }
    }

    /// The decisions of a project (`None` is the user's), ordered by key.
    pub fn list(
        &self,
        project_id: Option<&str>,
        kind: Option<TrustedResourceKind>,
    ) -> Result<Vec<TrustedResource>> {
        let kind = kind.map(|kind| wire(&kind));
        let rows = self.rows();
        let mut matching = Vec::new();
        for ((row_kind, row_project, _), (_, entry)) in rows.iter() {
            if row_project.as_deref() != project_id
                || kind.as_ref().is_some_and(|kind| kind != row_kind)
            {
                continue;
            }
            matching.push(entry.clone().map_err(ConfigError::Message)?);
        }
        matching.sort_by(|a, b| (&a.resource_key, &a.id).cmp(&(&b.resource_key, &b.id)));
        Ok(matching)
    }

    /// What the user decided about this content. A row that cannot be read is no approval.
    pub fn state(
        &self,
        kind: TrustedResourceKind,
        project_id: Option<&str>,
        resource_key: &str,
        content_digest: &str,
    ) -> TrustState {
        match self.find(kind, project_id, resource_key) {
            Ok(row) => state_of(row.as_ref(), content_digest),
            Err(_) => TrustState::NeedsReview,
        }
    }

    pub fn is_trusted(
        &self,
        kind: TrustedResourceKind,
        project_id: Option<&str>,
        resource_key: &str,
        content_digest: &str,
    ) -> bool {
        self.state(kind, project_id, resource_key, content_digest) == TrustState::Trusted
    }

    /// Records the user's decision, replacing an earlier one for the same resource. Left out,
    /// `grants` keeps those of the existing decision.
    pub async fn decide(
        &self,
        decision: TrustDecision,
        id: Option<String>,
    ) -> Result<TrustedResource> {
        let grants = match &decision.grants {
            None => None,
            Some(grants) => {
                let value = serde_json::to_value(grants)
                    .map_err(|error| ConfigError::msg(error.to_string()))?;
                Some(parse_grants(decision.kind, &value)?)
            }
        };
        let (mirror, generation) = (self.mirror.clone(), self.generation.clone());
        self.db
            .call(move |session| {
                session.transaction(|session| {
                    let key = key(
                        decision.kind,
                        decision.project_id.as_deref(),
                        &decision.resource_key,
                    );
                    let existing = readable(session.conn(), &key)?;
                    let now = now_iso();
                    let grants = match grants {
                        Some(grants) => grants,
                        None => {
                            let old = existing.as_ref().and_then(|row| row.grants.as_ref());
                            serde_json::to_value(old)
                                .map_err(|error| ConfigError::msg(error.to_string()))?
                        }
                    };
                    let row = parse_row(&json!({
                        "id": existing.as_ref().map(|row| row.id.clone())
                            .or(id)
                            .unwrap_or_else(|| crate::ids::create_id("trust")),
                        "kind": decision.kind,
                        "projectId": decision.project_id,
                        "resourceKey": key.2,
                        "name": decision.name,
                        "contentDigest": decision.content_digest,
                        "status": decision.status,
                        "grants": grants,
                        "createdAt": existing.as_ref().map_or(&now, |row| &row.created_at),
                        "updatedAt": now,
                    }))?;
                    // An existing decision changes in place, keeping its row's position.
                    if existing.is_some() {
                        update_row(session.conn(), &row)?;
                    } else {
                        replace_row(session.conn(), &row)?;
                    }
                    publish(session, &mirror, &generation, key)?;
                    Ok::<_, ConfigError>(row)
                })
            })
            .await
    }

    pub async fn delete(&self, id: String) -> Result<()> {
        let (mirror, generation) = (self.mirror.clone(), self.generation.clone());
        let key = self
            .rows()
            .iter()
            .find(|(_, (row_id, _))| *row_id == id)
            .map(|(key, _)| key.clone());
        self.db
            .call(move |session| {
                session.transaction(|session| {
                    session
                        .conn()
                        .execute("DELETE FROM trusted_resource WHERE id = ?1", [&id])?;
                    match key {
                        Some(key) => publish(session, &mirror, &generation, key),
                        None => {
                            session.after_commit(move || generation.bump());
                            Ok(())
                        }
                    }
                })
            })
            .await
    }

    /// Forgets the decisions about files Nerve removed on the user's behalf.
    pub async fn revoke(
        &self,
        kind: TrustedResourceKind,
        project_id: Option<String>,
        paths: Vec<String>,
    ) -> Result<()> {
        let (mirror, generation) = (self.mirror.clone(), self.generation.clone());
        self.db
            .call(move |session| {
                session.transaction(|session| {
                    for path in paths {
                        let key = key(kind, project_id.as_deref(), &path);
                        if select_row(session.conn(), &key)?.is_none() {
                            continue;
                        }
                        session.conn().execute(
                            "DELETE FROM trusted_resource WHERE kind = ?1 AND project_id IS ?2 AND resource_key = ?3",
                            params![key.0, key.1, key.2],
                        )?;
                        publish(session, &mirror, &generation, key)?;
                    }
                    Ok::<_, ConfigError>(())
                })
            })
            .await
    }

    /// A deleted project took its rows with it (SQLite cascades); drops them from memory.
    pub fn project_removed(&self, project_id: &str) {
        self.mirror
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(_, project, _), _| project.as_deref() != Some(project_id));
        self.generation.bump();
    }

    /// The row, for user decisions already recorded as `status`.
    pub fn status(
        &self,
        kind: TrustedResourceKind,
        project_id: Option<&str>,
        resource_key: &str,
    ) -> Option<TrustedResourceStatus> {
        self.find(kind, project_id, resource_key)
            .ok()
            .flatten()
            .map(|row| row.status)
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
