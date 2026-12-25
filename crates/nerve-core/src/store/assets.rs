use super::{rows, text_of};
use crate::error::{Error, Result};
use nerve_contracts::Asset;
use nerve_storage::db::rusqlite::{self, Connection, Row, params};
use serde_json::{Value, json};

fn map(row: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": row.get::<_, String>("id")?,
        "conversationId": row.get::<_, String>("conversation_id")?,
        "eventId": row.get::<_, Option<String>>("event_id")?,
        "toolCallId": row.get::<_, Option<String>>("tool_call_id")?,
        "asyncBashId": row.get::<_, Option<String>>("async_bash_id")?,
        "category": row.get::<_, String>("category")?,
        "logicalPath": row.get::<_, String>("logical_path")?,
        "digest": row.get::<_, Option<String>>("digest")?,
        "byteLength": row.get::<_, i64>("byte_length")?,
        "mediaType": row.get::<_, Option<String>>("media_type")?,
        "createdAt": row.get::<_, String>("created_at")?,
    }))
}

fn query(db: &Connection, sql: &str, params: impl rusqlite::Params) -> Result<Vec<Asset>> {
    rows(db, sql, params, map)?
        .into_iter()
        .map(super::decode)
        .collect()
}

pub fn get(db: &Connection, id: &str) -> Result<Option<Asset>> {
    Ok(query(db, "SELECT * FROM asset WHERE id = ?", [id])?.pop())
}

pub fn list(db: &Connection, conversation_id: &str) -> Result<Vec<Asset>> {
    query(
        db,
        "SELECT * FROM asset WHERE conversation_id = ? ORDER BY created_at, id",
        [conversation_id],
    )
}

pub fn insert(db: &Connection, row: &Asset) -> Result<()> {
    db.execute(
        "INSERT INTO asset (id, conversation_id, event_id, tool_call_id, async_bash_id, category, logical_path, digest, byte_length, media_type, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            row.id,
            row.conversation_id,
            row.event_id,
            row.tool_call_id,
            row.async_bash_id,
            text_of(&row.category)?,
            row.logical_path,
            row.digest,
            row.byte_length as i64,
            row.media_type,
            row.created_at
        ],
    )?;
    Ok(())
}

pub fn update(db: &Connection, row: &Asset) -> Result<()> {
    let changed = db.execute(
        "UPDATE asset SET event_id = ?, tool_call_id = ?, async_bash_id = ?, category = ?, logical_path = ?, digest = ?, byte_length = ?, media_type = ? WHERE id = ?",
        params![
            row.event_id,
            row.tool_call_id,
            row.async_bash_id,
            text_of(&row.category)?,
            row.logical_path,
            row.digest,
            row.byte_length as i64,
            row.media_type,
            row.id
        ],
    )?;
    if changed == 0 {
        return Err(Error::not_found(format!("Asset not found: {}", row.id)));
    }
    Ok(())
}

/// Attaches the conversation's still unlinked assets to the event that names them.
pub fn link_to_event(
    db: &Connection,
    conversation_id: &str,
    asset_ids: &[String],
    event_id: &str,
) -> Result<()> {
    for id in asset_ids {
        db.prepare_cached(
            "UPDATE asset SET event_id = ? WHERE id = ? AND event_id IS NULL AND conversation_id = ?",
        )?
        .execute([event_id, id, conversation_id])?;
    }
    Ok(())
}

pub fn delete(db: &Connection, id: &str) -> Result<()> {
    db.execute("DELETE FROM asset WHERE id = ?", [id])?;
    Ok(())
}
