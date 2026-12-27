use super::{json_column, optional_json_column, rows, stringify, text_of};
use crate::error::{Error, Result};
use nerve_contracts::ToolCall;
use nerve_storage::db::rusqlite::{self, Connection, Row, params};
use serde_json::{Value, json};

fn map(row: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": row.get::<_, String>("id")?,
        "conversationId": row.get::<_, String>("conversation_id")?,
        "turnId": row.get::<_, String>("turn_id")?,
        "providerCallId": row.get::<_, Option<String>>("provider_call_id")?,
        "assistantEventId": row.get::<_, Option<String>>("assistant_event_id")?,
        "contentIndex": row.get::<_, Option<i64>>("content_index")?,
        "origin": row.get::<_, String>("origin")?,
        "toolName": row.get::<_, String>("tool_name")?,
        "arguments": json_column(row, "arguments")?,
        "state": row.get::<_, String>("state")?,
        "supervision": optional_json_column(row, "supervision")?,
        "interaction": optional_json_column(row, "interaction")?,
        "executionClaim": row.get::<_, Option<String>>("execution_claim")?,
        "updatedAt": row.get::<_, String>("updated_at")?,
    }))
}

fn query(db: &Connection, sql: &str, params: impl rusqlite::Params) -> Result<Vec<ToolCall>> {
    rows(db, sql, params, map)?
        .into_iter()
        .map(super::decode)
        .collect()
}

/// Ids without decoding damaged work.
pub fn ids(db: &Connection, conversation_id: &str) -> Result<Vec<String>> {
    rows(
        db,
        "SELECT id FROM tool_call WHERE conversation_id = ?",
        [conversation_id],
        |row| row.get(0),
    )
}

pub fn get(db: &Connection, id: &str) -> Result<Option<ToolCall>> {
    Ok(query(db, "SELECT * FROM tool_call WHERE id = ?", [id])?.pop())
}

pub fn list(db: &Connection, conversation_id: &str) -> Result<Vec<ToolCall>> {
    query(
        db,
        "SELECT * FROM tool_call WHERE conversation_id = ? ORDER BY updated_at, id",
        [conversation_id],
    )
}

pub fn count(db: &Connection, conversation_id: &str) -> Result<i64> {
    Ok(db
        .prepare_cached("SELECT COUNT(*) FROM tool_call WHERE conversation_id = ?")?
        .query_row([conversation_id], |row| row.get(0))?)
}

pub fn count_turn(db: &Connection, conversation_id: &str, turn_id: &str) -> Result<i64> {
    Ok(db
        .prepare_cached("SELECT COUNT(*) FROM tool_call WHERE conversation_id = ? AND turn_id = ?")?
        .query_row([conversation_id, turn_id], |row| row.get(0))?)
}

pub fn list_all(db: &Connection) -> Result<Vec<ToolCall>> {
    query(db, "SELECT * FROM tool_call ORDER BY updated_at, id", [])
}

pub fn insert(db: &Connection, row: &ToolCall) -> Result<()> {
    db.execute(
        "INSERT INTO tool_call (id, conversation_id, turn_id, provider_call_id, assistant_event_id, content_index, origin, tool_name, arguments, state, supervision, interaction, execution_claim, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            row.id,
            row.conversation_id,
            row.turn_id,
            row.provider_call_id,
            row.assistant_event_id,
            row.content_index.map(|index| index as i64),
            text_of(&row.origin)?,
            row.tool_name,
            stringify(&row.arguments)?,
            text_of(&row.state)?,
            row.supervision.as_ref().map(stringify).transpose()?,
            row.interaction.as_ref().map(stringify).transpose()?,
            row.execution_claim,
            row.updated_at
        ],
    )?;
    Ok(())
}

pub fn update(db: &Connection, row: &ToolCall) -> Result<()> {
    let changed = db.execute(
        "UPDATE tool_call SET turn_id = ?, provider_call_id = ?, assistant_event_id = ?, content_index = ?, origin = ?, tool_name = ?, arguments = ?, state = ?, supervision = ?, interaction = ?, execution_claim = ?, updated_at = ? WHERE id = ?",
        params![
            row.turn_id,
            row.provider_call_id,
            row.assistant_event_id,
            row.content_index.map(|index| index as i64),
            text_of(&row.origin)?,
            row.tool_name,
            stringify(&row.arguments)?,
            text_of(&row.state)?,
            row.supervision.as_ref().map(stringify).transpose()?,
            row.interaction.as_ref().map(stringify).transpose()?,
            row.execution_claim,
            row.updated_at,
            row.id
        ],
    )?;
    if changed == 0 {
        return Err(Error::not_found(format!("ToolCall not found: {}", row.id)));
    }
    Ok(())
}

pub fn delete(db: &Connection, id: &str) -> Result<()> {
    db.execute("DELETE FROM tool_call WHERE id = ?", [id])?;
    Ok(())
}
