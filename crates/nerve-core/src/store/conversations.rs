use super::{rows, text_of};
use crate::error::{Error, Result};
use crate::ports::ContextRow;
use crate::store::references;
use nerve_contracts::{Conversation, ConversationStatus, ConversationSummary};
use nerve_storage::db::rusqlite::{self, Connection, Row, params, types::Type};
use serde_json::{Value, json};

fn column_error(error: impl std::error::Error + Send + Sync + 'static) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, Type::Text, Box::new(error))
}

fn map(row: &Row<'_>) -> rusqlite::Result<Conversation> {
    let status: String = row.get("status")?;
    let status: ConversationStatus =
        serde_json::from_value(Value::String(status)).map_err(column_error)?;
    let paused: i64 = row.get("paused")?;
    Ok(Conversation {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        parent_conversation_id: row.get("parent_conversation_id")?,
        parent_tool_call_id: row.get("parent_tool_call_id")?,
        head_event_id: row.get("head_event_id")?,
        title: row.get("title")?,
        status,
        status_event_sequence: row.get::<_, i64>("status_event_sequence")? as u64,
        status_cleared_at: row.get("status_cleared_at")?,
        paused: paused == 1,
        next_input_sequence: row.get::<_, i64>("next_input_sequence")? as u64,
        pinned_at: row.get("pinned_at")?,
        completed_at: row.get("completed_at")?,
        last_user_message_at: row.get("last_user_message_at")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

pub fn get(db: &Connection, id: &str) -> Result<Option<Conversation>> {
    Ok(rows(db, "SELECT * FROM conversation WHERE id = ?", [id], map)?.pop())
}

pub fn require(db: &Connection, id: &str) -> Result<Conversation> {
    get(db, id)?.ok_or_else(|| Error::not_found(format!("Conversation not found: {id}")))
}

pub fn exists(db: &Connection, id: &str) -> Result<bool> {
    Ok(db
        .prepare_cached("SELECT 1 FROM conversation WHERE id = ?")?
        .exists([id])?)
}

/// Ids in id order, without parsing anything else.
pub fn identities(db: &Connection) -> Result<Vec<(String, Option<String>)>> {
    rows(
        db,
        "SELECT id, parent_conversation_id FROM conversation ORDER BY id",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
}

/// What deletion and failure reports need, also of a row that does not parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawIdentity {
    pub id: String,
    pub title: String,
    pub project_id: String,
    pub project_name: String,
    pub parent_conversation_id: Option<String>,
}

pub fn raw_identity(db: &Connection, id: &str) -> Result<Option<RawIdentity>> {
    let sql = "SELECT c.id, c.title, c.project_id, c.parent_conversation_id, p.name AS project_name
      FROM conversation c LEFT JOIN project p ON p.id = c.project_id WHERE c.id = ?";
    Ok(rows(db, sql, [id], |row| {
        let id: String = row.get("id")?;
        let project_id: String = row.get("project_id")?;
        Ok(RawIdentity {
            title: row.get("title").unwrap_or_else(|_| id.clone()),
            project_name: row
                .get("project_name")
                .unwrap_or_else(|_| project_id.clone()),
            parent_conversation_id: row.get("parent_conversation_id")?,
            id,
            project_id,
        })
    })?
    .pop())
}

pub fn titles(db: &Connection, project_id: &str) -> Result<Vec<String>> {
    rows(
        db,
        "SELECT title FROM conversation WHERE project_id = ?",
        [project_id],
        |row| row.get(0),
    )
}

pub fn parent_id(db: &Connection, id: &str) -> Result<Option<String>> {
    Ok(rows(
        db,
        "SELECT parent_conversation_id FROM conversation WHERE id = ?",
        [id],
        |row| row.get::<_, Option<String>>(0),
    )?
    .pop()
    .flatten())
}

/// The conversations that background commands or sub-agents run for.
pub fn with_background_work(db: &Connection) -> Result<Vec<String>> {
    rows(
        db,
        "SELECT conversation_id FROM async_bash WHERE status = 'running'
        UNION SELECT parent_conversation_id FROM conversation
        WHERE parent_conversation_id IS NOT NULL AND status = 'running' AND paused = 0",
        [],
        |row| row.get(0),
    )
}

/// Ids and names of the sub-agents at work.
pub fn running_children(db: &Connection, id: &str) -> Result<Vec<(String, String)>> {
    rows(
        db,
        "SELECT id, title FROM conversation
        WHERE parent_conversation_id = ? AND status = 'running' AND paused = 0
        ORDER BY created_at, id",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
}

pub fn insert(db: &Connection, row: &Conversation, working_directory: &str) -> Result<()> {
    db.execute(
        "INSERT INTO conversation (id, project_id, parent_conversation_id, parent_tool_call_id, head_event_id, title, status, status_event_sequence, status_cleared_at, paused, next_input_sequence, pinned_at, completed_at, last_user_message_at, created_at, updated_at, working_directory) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            row.id,
            row.project_id,
            row.parent_conversation_id,
            row.parent_tool_call_id,
            row.head_event_id,
            row.title,
            text_of(&row.status)?,
            row.status_event_sequence as i64,
            row.status_cleared_at,
            i64::from(row.paused),
            row.next_input_sequence as i64,
            row.pinned_at,
            row.completed_at,
            row.last_user_message_at,
            row.created_at,
            row.updated_at,
            working_directory
        ],
    )?;
    Ok(())
}

/// Writes all mutable columns. Read, change and call this in one job.
pub fn update(db: &Connection, row: &Conversation) -> Result<()> {
    db.prepare_cached(
        "UPDATE conversation SET head_event_id = ?, title = ?, status = ?, status_event_sequence = ?, status_cleared_at = ?, paused = ?, next_input_sequence = ?, pinned_at = ?, completed_at = ?, last_user_message_at = ?, updated_at = ? WHERE id = ?",
    )?
    .execute(params![
        row.head_event_id,
        row.title,
        text_of(&row.status)?,
        row.status_event_sequence as i64,
        row.status_cleared_at,
        i64::from(row.paused),
        row.next_input_sequence as i64,
        row.pinned_at,
        row.completed_at,
        row.last_user_message_at,
        row.updated_at,
        row.id
    ])?;
    Ok(())
}

/// Reads, changes and writes a row.
pub fn modify(
    db: &Connection,
    id: &str,
    change: impl FnOnce(&mut Conversation),
) -> Result<Conversation> {
    let mut row = require(db, id)?;
    change(&mut row);
    update(db, &row)?;
    Ok(row)
}

pub fn descendant_ids(db: &Connection, id: &str) -> Result<Vec<String>> {
    rows(
        db,
        "WITH RECURSIVE descendants(id) AS (
      SELECT id FROM conversation WHERE parent_conversation_id = ?
      UNION SELECT c.id FROM conversation c JOIN descendants d ON c.parent_conversation_id = d.id
    ) SELECT id FROM descendants",
        [id],
        |row| row.get(0),
    )
}

pub fn context(db: &Connection, id: &str) -> Result<Option<ContextRow>> {
    Ok(rows(
        db,
        "SELECT id, working_directory FROM conversation WHERE id = ?",
        [id],
        |row| {
            Ok(ContextRow {
                conversation_id: row.get(0)?,
                working_directory: row.get(1)?,
            })
        },
    )?
    .pop())
}

pub fn set_working_directory(db: &Connection, id: &str, directory: &str) -> Result<()> {
    db.execute(
        "UPDATE conversation SET working_directory=? WHERE id=?",
        [directory, id],
    )?;
    Ok(())
}

pub fn delete(db: &Connection, id: &str) -> Result<()> {
    db.execute("DELETE FROM conversation WHERE id = ?", [id])?;
    Ok(())
}

// Queue rows disappear on delivery. Keep the original acceptance timestamp in
// user-message payloads, falling back to event time for historical messages. No index finds
// these events, so a conversation without a parent must not search its whole history.
const LAST_PARENT_PROMPT: &str = "(SELECT MAX(prompt_at) FROM (
  SELECT accepted_at AS prompt_at FROM input_queue
  WHERE conversation_id = c.id AND source = 'parent_conversation'
    AND sender_conversation_id = c.parent_conversation_id
  UNION ALL
  SELECT COALESCE(CASE WHEN json_valid(payload) THEN json_extract(payload, '$.acceptedAt') END, created_at) AS prompt_at
  FROM conversation_event WHERE conversation_id = c.id AND event_type = 'user_message'
    AND CASE WHEN json_valid(payload) THEN json_extract(payload, '$.source') END = 'parent_conversation'
    AND CASE WHEN json_valid(payload) THEN json_extract(payload, '$.senderConversationId') END = c.parent_conversation_id
) WHERE c.parent_conversation_id IS NOT NULL)";

// Seed only the requested rows, so list reads traverse each selected subtree once.
fn summary_query(filter: &str) -> String {
    format!(
        "WITH RECURSIVE selected AS (SELECT * FROM conversation WHERE {filter}),
    descendants(root_id, id) AS (
      SELECT id, id FROM selected
      UNION ALL
      SELECT d.root_id, c.id FROM conversation c
      JOIN descendants d ON c.parent_conversation_id = d.id
    )
    SELECT c.*, {LAST_PARENT_PROMPT} AS last_parent_prompt_at,
      (SELECT COUNT(*) FROM conversation child WHERE child.parent_conversation_id = c.id) AS child_count,
      EXISTS(SELECT 1 FROM descendants d JOIN conversation work ON work.id = d.id
        WHERE d.root_id = c.id AND (
          (d.id != c.id AND work.status IN ('running', 'waiting')) OR
          EXISTS(SELECT 1 FROM async_bash b WHERE b.conversation_id = d.id AND b.status = 'running') OR
          (work.paused = 0 AND EXISTS(SELECT 1 FROM input_queue q WHERE q.conversation_id = d.id AND q.wake_when_idle = 1))
        )) AS pending_work,
      (SELECT json_object('conversationId', owner.id, 'conversationTitle', owner.title,
          'toolCallId', t.id, 'kind', CASE WHEN t.state = 'awaiting_approval' THEN 'approval'
            ELSE CASE WHEN json_valid(t.interaction) THEN json_extract(t.interaction, '$.kind') END END)
        FROM descendants d JOIN tool_call t ON t.conversation_id = d.id
        JOIN conversation owner ON owner.id = d.id
        WHERE d.root_id = c.id AND t.state IN ('awaiting_approval', 'awaiting_input')
        ORDER BY t.updated_at, t.id LIMIT 1) AS pending_input
    FROM selected c"
    )
}

/// The summary without the configuration fields and references.
fn map_summary(row: &Row<'_>) -> rusqlite::Result<Value> {
    let conversation = map(row)?;
    let pending_input: Option<String> = row.get("pending_input")?;
    let pending_input: Value = match pending_input {
        Some(text) => nerve_compat::json::parse(&text).map_err(column_error)?,
        None => Value::Null,
    };
    Ok(json!({
        "id": conversation.id,
        "projectId": conversation.project_id,
        "parentConversationId": conversation.parent_conversation_id,
        "parentToolCallId": conversation.parent_tool_call_id,
        "title": conversation.title,
        "status": conversation.status,
        "statusClearedAt": conversation.status_cleared_at,
        "paused": conversation.paused,
        "pinnedAt": conversation.pinned_at,
        "completedAt": conversation.completed_at,
        "lastUserMessageAt": conversation.last_user_message_at,
        "createdAt": conversation.created_at,
        "updatedAt": conversation.updated_at,
        "lastParentPromptAt": row.get::<_, Option<String>>("last_parent_prompt_at")?,
        "childCount": row.get::<_, i64>("child_count")?,
        "pendingWork": row.get::<_, i64>("pending_work")? == 1,
        "pendingInput": pending_input,
    }))
}

fn complete(
    db: &Connection,
    mut summaries: Vec<Value>,
    failures: &mut Vec<(String, String)>,
) -> Result<Vec<ConversationSummary>> {
    let ids: Vec<String> = summaries
        .iter()
        .filter_map(|summary| summary["id"].as_str().map(str::to_owned))
        .collect();
    let mut found = references::load(db, &ids)?;
    let mut complete = Vec::with_capacity(summaries.len());
    for summary in &mut summaries {
        let id = summary["id"].as_str().unwrap_or_default().to_owned();
        summary["references"] = serde_json::to_value(found.remove(&id).unwrap_or_default())?;
        match super::decode(summary.take()) {
            Ok(summary) => complete.push(summary),
            Err(error) => failures.push((id, error.message)),
        }
    }
    Ok(complete)
}

pub fn summary(db: &Connection, id: &str) -> Result<Option<ConversationSummary>> {
    let found = rows(db, &summary_query("id = ?"), [id], map_summary)?;
    let mut failures = Vec::new();
    let summary = complete(db, found, &mut failures)?.pop();
    match failures.pop() {
        Some((_, message)) => Err(Error::internal(message)),
        None => Ok(summary),
    }
}

/// The summaries, and the id and error of every row that does not parse.
pub type Listing = (Vec<ConversationSummary>, Vec<(String, String)>);

/// Pinned first, then newest.
pub fn list(db: &Connection, project_id: &str, parent: Option<&str>) -> Result<Listing> {
    let sql = format!(
        "{} ORDER BY c.pinned_at DESC, c.updated_at DESC, c.id",
        summary_query("project_id = ? AND parent_conversation_id IS ?")
    );
    let mut statement = db.prepare_cached(&sql)?;
    let mut found = statement.query(params![project_id, parent])?;
    let mut summaries = Vec::new();
    let mut failures = Vec::new();
    while let Some(row) = found.next()? {
        match map_summary(row) {
            Ok(summary) => summaries.push(summary),
            Err(error) => failures.push((row.get::<_, String>("id")?, error.to_string())),
        }
    }
    let summaries = complete(db, summaries, &mut failures)?;
    Ok((summaries, failures))
}
