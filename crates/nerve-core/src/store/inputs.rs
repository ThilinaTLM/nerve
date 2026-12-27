use super::{json_column, rows, stringify, text_of};
use crate::error::{Error, Result};
use nerve_contracts::{InputSource, QueuedInput};
use nerve_storage::db::rusqlite::{self, Connection, Row, params};
use serde_json::json;

fn map(row: &Row<'_>) -> rusqlite::Result<serde_json::Value> {
    Ok(json!({
        "inputId": row.get::<_, String>("input_id")?,
        "conversationId": row.get::<_, String>("conversation_id")?,
        "acceptanceSequence": row.get::<_, i64>("acceptance_sequence")?,
        "source": row.get::<_, String>("source")?,
        "senderConversationId": row.get::<_, Option<String>>("sender_conversation_id")?,
        "content": json_column(row, "content")?,
        "deliveryTarget": row.get::<_, String>("delivery_target")?,
        "targetExecutionId": row.get::<_, Option<String>>("target_execution_id")?,
        "wakeWhenIdle": row.get::<_, i64>("wake_when_idle")? == 1,
        "acceptedAt": row.get::<_, String>("accepted_at")?,
    }))
}

fn decoded(found: Vec<serde_json::Value>) -> Result<Vec<QueuedInput>> {
    found.into_iter().map(super::decode).collect()
}

pub fn get(db: &Connection, input_id: &str) -> Result<Option<QueuedInput>> {
    Ok(decoded(rows(
        db,
        "SELECT * FROM input_queue WHERE input_id = ?",
        [input_id],
        map,
    )?)?
    .pop())
}

/// The conversations with queued input.
pub fn conversations(db: &Connection) -> Result<Vec<String>> {
    rows(
        db,
        "SELECT DISTINCT conversation_id FROM input_queue ORDER BY conversation_id",
        [],
        |row| row.get(0),
    )
}

pub fn list(db: &Connection, conversation_id: &str) -> Result<Vec<QueuedInput>> {
    decoded(rows(
        db,
        "SELECT * FROM input_queue WHERE conversation_id = ? ORDER BY acceptance_sequence",
        [conversation_id],
        map,
    )?)
}

/// Assigns the next acceptance sequence and inserts. Call inside a transaction.
pub fn insert(db: &Connection, mut row: QueuedInput) -> Result<QueuedInput> {
    let (sequence, parent): (i64, Option<String>) = db
        .prepare_cached(
            "UPDATE conversation SET next_input_sequence = next_input_sequence + 1 WHERE id = ? RETURNING next_input_sequence - 1 AS sequence, parent_conversation_id",
        )?
        .query_row([&row.conversation_id], |found| Ok((found.get(0)?, found.get(1)?)))
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => Error::not_found(format!(
                "Conversation not found: {}",
                row.conversation_id
            )),
            other => other.into(),
        })?;
    row.acceptance_sequence = sequence as u64;
    if row.source == InputSource::ParentConversation && row.sender_conversation_id != parent {
        return Err(Error::invalid(
            "Input sender must be the receiving conversation's parent",
        ));
    }
    db.execute(
        "INSERT INTO input_queue (input_id, conversation_id, acceptance_sequence, source, sender_conversation_id, content, delivery_target, target_execution_id, wake_when_idle, accepted_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            row.input_id,
            row.conversation_id,
            sequence,
            text_of(&row.source)?,
            row.sender_conversation_id,
            stringify(&row.content)?,
            text_of(&row.delivery_target)?,
            row.target_execution_id,
            i64::from(row.wake_when_idle),
            row.accepted_at
        ],
    )?;
    Ok(row)
}

pub fn delete(db: &Connection, input_id: &str) -> Result<()> {
    db.execute("DELETE FROM input_queue WHERE input_id = ?", [input_id])?;
    Ok(())
}
