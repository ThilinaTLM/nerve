use super::{rows, text_of};
use crate::error::{Error, Result};
use nerve_contracts::AsyncBash;
use nerve_storage::db::rusqlite::{self, Connection, Row, params};
use serde_json::{Value, json};

fn map(row: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": row.get::<_, String>("id")?,
        "conversationId": row.get::<_, String>("conversation_id")?,
        "toolCallId": row.get::<_, String>("tool_call_id")?,
        "command": row.get::<_, String>("command")?,
        "workingDirectory": row.get::<_, String>("working_directory")?,
        "status": row.get::<_, String>("status")?,
        "processRef": row.get::<_, Option<String>>("process_ref")?,
        "exitCode": row.get::<_, Option<i64>>("exit_code")?,
        "startedAt": row.get::<_, String>("started_at")?,
        "finishedAt": row.get::<_, Option<String>>("finished_at")?,
    }))
}

fn query(db: &Connection, sql: &str, params: impl rusqlite::Params) -> Result<Vec<AsyncBash>> {
    rows(db, sql, params, map)?
        .into_iter()
        .map(super::decode)
        .collect()
}

/// Ids without decoding damaged work.
pub fn ids(db: &Connection, conversation_id: &str) -> Result<Vec<String>> {
    rows(
        db,
        "SELECT id FROM async_bash WHERE conversation_id = ?",
        [conversation_id],
        |row| row.get(0),
    )
}

pub fn any_running(db: &Connection, conversation_id: &str) -> Result<bool> {
    Ok(db
        .prepare_cached(
            "SELECT 1 FROM async_bash WHERE conversation_id = ? AND status = 'running'",
        )?
        .exists([conversation_id])?)
}

pub fn get(db: &Connection, id: &str) -> Result<Option<AsyncBash>> {
    Ok(query(db, "SELECT * FROM async_bash WHERE id = ?", [id])?.pop())
}

pub fn list(db: &Connection, conversation_id: &str) -> Result<Vec<AsyncBash>> {
    query(
        db,
        "SELECT * FROM async_bash WHERE conversation_id = ? ORDER BY started_at, id",
        [conversation_id],
    )
}

pub fn insert(db: &Connection, row: &AsyncBash) -> Result<()> {
    db.execute(
        "INSERT INTO async_bash (id, conversation_id, tool_call_id, command, working_directory, status, process_ref, exit_code, started_at, finished_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            row.id,
            row.conversation_id,
            row.tool_call_id,
            row.command,
            row.working_directory,
            text_of(&row.status)?,
            row.process_ref,
            row.exit_code,
            row.started_at,
            row.finished_at
        ],
    )?;
    Ok(())
}

pub fn update(db: &Connection, row: &AsyncBash) -> Result<()> {
    let changed = db.execute(
        "UPDATE async_bash SET tool_call_id = ?, command = ?, working_directory = ?, status = ?, process_ref = ?, exit_code = ?, started_at = ?, finished_at = ? WHERE id = ?",
        params![
            row.tool_call_id,
            row.command,
            row.working_directory,
            text_of(&row.status)?,
            row.process_ref,
            row.exit_code,
            row.started_at,
            row.finished_at,
            row.id
        ],
    )?;
    if changed == 0 {
        return Err(Error::not_found(format!("AsyncBash not found: {}", row.id)));
    }
    Ok(())
}
