use super::{parse_json, rows, stringify, text_of};
use crate::error::{Error, Result};
use crate::event::Event;
use nerve_contracts::{
    ConversationEventType, ConversationGetUsageResult, ConversationUsageSummary, EventTreeNode,
    LlmRepresentation,
};
use nerve_storage::db::rusqlite::{
    self, Connection, OptionalExtension as _, Row, params, types::Type,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

fn parsed<T: DeserializeOwned>(row: &Row<'_>, name: &str) -> rusqlite::Result<T> {
    let text: String = row.get(name)?;
    serde_json::from_value(Value::String(text))
        .map_err(|error| rusqlite::Error::FromSqlConversionFailure(0, Type::Text, Box::new(error)))
}

/// A row whose payload is still text, so that it can be parsed off the database thread.
pub struct StoredEvent {
    /// With a null payload.
    event: Event,
    payload: String,
}

impl StoredEvent {
    fn parse(mut self) -> rusqlite::Result<Event> {
        self.event.payload = parse_json(&self.payload)?;
        Ok(self.event)
    }
}

/// The client copies of rows, not checked against the event schema.
pub fn transferred(found: Vec<StoredEvent>) -> Result<Vec<Event>> {
    found
        .into_iter()
        .map(|row| Ok(row.parse()?.transferred()))
        .collect()
}

/// A row as stored, not checked against the event schema.
fn map(row: &Row<'_>) -> rusqlite::Result<Event> {
    stored(row)?.parse()
}

fn stored(row: &Row<'_>) -> rusqlite::Result<StoredEvent> {
    let event = Event {
        id: row.get("id")?,
        conversation_id: row.get("conversation_id")?,
        sequence: row.get::<_, i64>("sequence")? as u64,
        previous_event_id: row.get("previous_event_id")?,
        kind: parsed::<ConversationEventType>(row, "event_type")?,
        llm_representation: parsed::<LlmRepresentation>(row, "llm_representation")?,
        turn_id: row.get("turn_id")?,
        input_id: row.get("input_id")?,
        payload: Value::Null,
        created_at: row.get("created_at")?,
    };
    Ok(StoredEvent {
        event,
        payload: row.get("payload")?,
    })
}

fn checked(found: Vec<Event>) -> Result<Vec<Event>> {
    for event in &found {
        event.validate()?;
    }
    Ok(found)
}

fn one(db: &Connection, sql: &str, params: impl rusqlite::Params) -> Result<Option<Event>> {
    Ok(checked(rows(db, sql, params, map)?)?.pop())
}

pub fn get(db: &Connection, id: &str) -> Result<Option<Event>> {
    one(db, "SELECT * FROM conversation_event WHERE id = ?", [id])
}

pub fn since(db: &Connection, conversation_id: &str, sequence: u64) -> Result<Vec<Event>> {
    checked(rows(
        db,
        "SELECT * FROM conversation_event WHERE conversation_id = ? AND sequence > ? ORDER BY sequence",
        params![conversation_id, sequence as i64],
        map,
    )?)
}

pub fn last_sequence(db: &Connection, conversation_id: &str) -> Result<u64> {
    let sequence: i64 = db
        .prepare_cached(
            "SELECT COALESCE(MAX(sequence), 0) AS sequence FROM conversation_event WHERE conversation_id = ?",
        )?
        .query_row([conversation_id], |row| row.get(0))?;
    Ok(sequence as u64)
}

pub fn latest_execution(db: &Connection, conversation_id: &str) -> Result<Option<Event>> {
    one(
        db,
        "SELECT * FROM conversation_event
        WHERE conversation_id = ? AND event_type = 'system_event'
          AND json_extract(payload, '$.subtype') = 'execution_state'
        ORDER BY sequence DESC LIMIT 1",
        [conversation_id],
    )
}

/// When the conversation last got somewhere. Cache refreshes happen while nothing else does.
pub fn last_step_at(db: &Connection, conversation_id: &str) -> Result<Option<String>> {
    Ok(db
        .prepare_cached(
            "SELECT created_at FROM conversation_event
            WHERE conversation_id = ? AND NOT (event_type = 'system_event'
              AND json_extract(payload, '$.subtype') = 'cache_warm')
            ORDER BY sequence DESC LIMIT 1",
        )?
        .query_row([conversation_id], |row| row.get(0))
        .optional()?)
}

pub fn last_prompt_at(db: &Connection, conversation_id: &str) -> Result<Option<String>> {
    Ok(db
        .prepare_cached(
            "SELECT created_at FROM conversation_event
            WHERE conversation_id = ? AND event_type = 'user_message'
            ORDER BY sequence DESC LIMIT 1",
        )?
        .query_row([conversation_id], |row| row.get(0))
        .optional()?)
}

pub fn find_by_input_id(db: &Connection, input_id: &str) -> Result<Option<Event>> {
    one(
        db,
        "SELECT * FROM conversation_event WHERE input_id = ?",
        [input_id],
    )
}

pub fn find_tool_response(db: &Connection, tool_call_id: &str) -> Result<Option<Event>> {
    one(
        db,
        "SELECT * FROM conversation_event
        WHERE event_type = 'tool_call_response'
          AND json_extract(payload, '$.toolCallId') = ?
        LIMIT 1",
        [tool_call_id],
    )
}

pub fn tool_response(
    db: &Connection,
    conversation_id: &str,
    tool_call_id: &str,
) -> Result<Option<Event>> {
    one(
        db,
        "SELECT * FROM conversation_event WHERE conversation_id = ? AND event_type = 'tool_call_response' AND json_extract(payload, '$.toolCallId') = ? LIMIT 1",
        [conversation_id, tool_call_id],
    )
}

/// Reads every row of a conversation and fails on the first that does not parse.
pub fn validate(db: &Connection, conversation_id: &str) -> Result<()> {
    let mut statement = db.prepare_cached(
        "SELECT * FROM conversation_event WHERE conversation_id = ? ORDER BY sequence",
    )?;
    let mut found = statement.query([conversation_id])?;
    while let Some(row) = found.next()? {
        map(row)?.validate()?;
    }
    Ok(())
}

/// An event to append; `sequence` and, by default, the predecessor are chosen here.
#[derive(Debug, Clone)]
pub struct NewEvent {
    pub id: String,
    pub conversation_id: String,
    pub previous_event_id: Option<Option<String>>,
    pub kind: ConversationEventType,
    pub llm_representation: LlmRepresentation,
    pub turn_id: Option<String>,
    pub input_id: Option<String>,
    pub payload: Value,
    pub created_at: String,
}

/// Appends at the head and moves it. Call inside a transaction.
pub fn append(db: &Connection, input: NewEvent) -> Result<Event> {
    let head: Option<String> = db
        .prepare_cached("SELECT head_event_id FROM conversation WHERE id = ?")?
        .query_row([&input.conversation_id], |row| row.get(0))
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => {
                Error::not_found(format!("Conversation not found: {}", input.conversation_id))
            }
            other => other.into(),
        })?;
    let event = Event {
        sequence: last_sequence(db, &input.conversation_id)? + 1,
        previous_event_id: input.previous_event_id.unwrap_or(head),
        id: input.id,
        conversation_id: input.conversation_id,
        kind: input.kind,
        llm_representation: input.llm_representation,
        turn_id: input.turn_id,
        input_id: input.input_id,
        payload: input.payload,
        created_at: input.created_at,
    };
    insert(db, &event)?;
    // Cache refreshes are bookkeeping, not activity: they must not reorder conversation lists.
    let touches = event.text("subtype") != Some("cache_warm")
        || event.kind != ConversationEventType::SystemEvent;
    db.prepare_cached(
        "UPDATE conversation SET head_event_id = ?, updated_at = COALESCE(?, updated_at),
        last_user_message_at = CASE WHEN ? = 'user_message' THEN ? ELSE last_user_message_at END WHERE id = ?",
    )?
    .execute(params![
        event.id,
        touches.then_some(&event.created_at),
        text_of(&event.kind)?,
        event.created_at,
        event.conversation_id
    ])?;
    Ok(event)
}

/// Inserts with the given sequence and leaves the head alone (forks).
pub fn insert(db: &Connection, event: &Event) -> Result<()> {
    event.validate()?;
    if let Some(previous) = &event.previous_event_id {
        let found = get(db, previous)?;
        if !found.is_some_and(|previous| {
            previous.conversation_id == event.conversation_id && previous.sequence < event.sequence
        }) {
            return Err(Error::internal(
                "Event predecessor must be an earlier event in the same conversation",
            ));
        }
    }
    db.prepare_cached(
        "INSERT INTO conversation_event
      (id, conversation_id, sequence, previous_event_id, event_type, llm_representation, turn_id, input_id, payload, created_at)
      VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )?
    .execute(params![
        event.id,
        event.conversation_id,
        event.sequence as i64,
        event.previous_event_id,
        text_of(&event.kind)?,
        text_of(&event.llm_representation)?,
        event.turn_id,
        event.input_id,
        stringify(&event.payload)?,
        event.created_at
    ])?;
    Ok(())
}

#[derive(Debug, Clone, Default)]
pub struct HistoryPage {
    /// `None` uses the conversation's head; `Some(None)` is an empty history.
    pub head_event_id: Option<Option<String>>,
    pub before_event_id: Option<String>,
    /// `None` is unlimited.
    pub limit: Option<i64>,
}

/// Walks from the page's first event only as far as the page reaches: a page of a long
/// conversation costs the same as one of a short conversation.
const PATH_SQL: &str = "WITH RECURSIVE path(id, previous_event_id, sequence) AS (
      SELECT id, previous_event_id, sequence FROM conversation_event WHERE conversation_id = ? AND id = ?
      UNION ALL SELECT e.id, e.previous_event_id, e.sequence FROM conversation_event e JOIN path p ON e.id = p.previous_event_id WHERE e.conversation_id = ?
      LIMIT ?
    ) SELECT e.* FROM conversation_event e JOIN path ON e.id = path.id ORDER BY e.sequence DESC";

/// The newest event of a page, or nothing when the page is empty.
fn page_start(
    db: &Connection,
    conversation_id: &str,
    page: &HistoryPage,
) -> Result<Option<String>> {
    let head = page_head(db, conversation_id, page)?;
    let Some(before) = &page.before_event_id else {
        return Ok(head);
    };
    Ok(db
        .prepare_cached(
            "SELECT previous_event_id FROM conversation_event WHERE conversation_id = ? AND id = ?",
        )?
        .query_row([conversation_id, before], |row| {
            row.get::<_, Option<String>>(0)
        })
        .optional()?
        .flatten())
}

/// The head of the selected path, or nothing for an empty history.
fn page_head(db: &Connection, conversation_id: &str, page: &HistoryPage) -> Result<Option<String>> {
    if page.limit.is_some_and(|limit| limit <= 0) {
        return Err(Error::invalid("History limit must be a positive integer"));
    }
    let head: Option<String> = db
        .prepare_cached("SELECT head_event_id FROM conversation WHERE id = ?")?
        .query_row([conversation_id], |row| row.get(0))
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => {
                Error::not_found(format!("Conversation not found: {conversation_id}"))
            }
            other => other.into(),
        })?;
    let head = page.head_event_id.clone().unwrap_or(head);
    if let Some(head) = &head
        && !get(db, head)?.is_some_and(|event| event.conversation_id == conversation_id)
    {
        return Err(Error::invalid(
            "History head must belong to the conversation",
        ));
    }
    Ok(head)
}

/// Newest first; `before_event_id` is exclusive, and the page is its ancestors.
pub fn path_from_head(
    db: &Connection,
    conversation_id: &str,
    page: &HistoryPage,
) -> Result<Vec<Event>> {
    let Some(start) = page_start(db, conversation_id, page)? else {
        return Ok(Vec::new());
    };
    checked(rows(
        db,
        PATH_SQL,
        params![
            conversation_id,
            start,
            conversation_id,
            page.limit.unwrap_or(i64::MAX)
        ],
        map,
    )?)
}

/// From the root to the head, oldest first.
pub fn path(db: &Connection, conversation_id: &str) -> Result<Vec<Event>> {
    let mut found = path_from_head(db, conversation_id, &HistoryPage::default())?;
    found.reverse();
    Ok(found)
}

/// From the root to `event_id` (inclusive), oldest first.
pub fn path_to(db: &Connection, conversation_id: &str, event_id: &str) -> Result<Vec<Event>> {
    let page = HistoryPage {
        head_event_id: Some(Some(event_id.to_owned())),
        ..HistoryPage::default()
    };
    let mut found = path_from_head(db, conversation_id, &page)?;
    found.reverse();
    Ok(found)
}

/// Raw payload bytes of a page; stays under the 4 MB protocol message limit.
pub const EVENT_PAGE_BYTES: usize = 2 * 1024 * 1024 + 512 * 1024;
const EVENT_OVERHEAD_BYTES: usize = 512;

/// The rows before the byte limit. The first row is always kept.
fn byte_limited(mut found: rusqlite::Rows<'_>) -> Result<Vec<StoredEvent>> {
    let mut page = Vec::new();
    let mut bytes = 2;
    while let Some(row) = found.next()? {
        let size = row.get_ref("payload")?.as_bytes().map_or(0, <[u8]>::len)
            + EVENT_OVERHEAD_BYTES
            + usize::from(!page.is_empty());
        if !page.is_empty() && bytes + size > EVENT_PAGE_BYTES {
            break;
        }
        page.push(stored(row)?);
        bytes += size;
    }
    Ok(page)
}

/// A page of the selected path for a client, newest first.
pub fn history_page(
    db: &Connection,
    conversation_id: &str,
    page: &HistoryPage,
) -> Result<Vec<Event>> {
    transferred(history_rows(db, conversation_id, page)?)
}

/// [`history_page`] before [`transferred`].
pub fn history_rows(
    db: &Connection,
    conversation_id: &str,
    page: &HistoryPage,
) -> Result<Vec<StoredEvent>> {
    let Some(start) = page_start(db, conversation_id, page)? else {
        return Ok(Vec::new());
    };
    let mut statement = db.prepare_cached(PATH_SQL)?;
    byte_limited(statement.query(params![
        conversation_id,
        start,
        conversation_id,
        page.limit.unwrap_or(i64::MAX)
    ])?)
}

/// Events after `sequence` for a client, at most 100, before [`transferred`].
pub fn since_rows(
    db: &Connection,
    conversation_id: &str,
    sequence: u64,
) -> Result<Vec<StoredEvent>> {
    let mut statement = db.prepare_cached(
        "SELECT * FROM conversation_event WHERE conversation_id = ? AND sequence > ? ORDER BY sequence LIMIT 100",
    )?;
    byte_limited(statement.query(params![conversation_id, sequence as i64])?)
}

const TREE_NODES_SQL: &str = "
SELECT id, previous_event_id, event_type, created_at,
  event_type = 'system_event' AND payload ->> '$.subtype' = 'cache_warm' AS cache_warm,
  CASE event_type
    WHEN 'user_message' THEN payload ->> '$.originalText'
    WHEN 'assistant_message' THEN (
      SELECT group_concat(value ->> '$.text', char(10) || char(10))
      FROM json_each(payload, '$.content') WHERE value ->> '$.type' = 'text')
    WHEN 'compaction' THEN payload ->> '$.summary'
  END AS text,
  CASE event_type WHEN 'assistant_message' THEN (
    SELECT count(*) FROM json_each(payload, '$.content')
    WHERE value ->> '$.type' = 'toolCall')
  END AS tool_calls
FROM conversation_event WHERE conversation_id = ? ORDER BY sequence";

/// Every branch, for drawing them. Cache refreshes are left out; their successors link to
/// the nearest kept ancestor.
pub fn tree_nodes(db: &Connection, conversation_id: &str) -> Result<Vec<EventTreeNode>> {
    let mut hidden = std::collections::HashMap::<String, Option<String>>::new();
    let mut nodes = Vec::new();
    let mut statement = db.prepare_cached(TREE_NODES_SQL)?;
    let mut found = statement.query([conversation_id])?;
    while let Some(row) = found.next()? {
        let id: String = row.get("id")?;
        let previous: Option<String> = row.get("previous_event_id")?;
        let previous = match previous.as_ref().and_then(|id| hidden.get(id)) {
            Some(kept) => kept.clone(),
            None => previous,
        };
        if row.get::<_, Option<i64>>("cache_warm")? == Some(1) {
            hidden.insert(id, previous);
            continue;
        }
        nodes.push(EventTreeNode {
            id,
            previous_event_id: previous,
            type_: parsed(row, "event_type")?,
            text: row.get::<_, Option<String>>("text")?.unwrap_or_default(),
            tool_calls: row.get::<_, Option<i64>>("tool_calls")?.unwrap_or(0) as u64,
            created_at: row.get("created_at")?,
        });
    }
    Ok(nodes)
}

const USAGE_SQL: &str = "WITH RECURSIVE agents(id) AS (
      SELECT id FROM conversation WHERE id = ?
      UNION SELECT c.id FROM conversation c JOIN agents a ON c.parent_conversation_id = a.id
    ) SELECT a.id = ? AS is_own, COUNT(DISTINCT a.id) AS agent_count,
      COALESCE(SUM(e.event_type = 'assistant_message'), 0) AS responseCount,
      COALESCE(SUM(e.event_type = 'system_event'), 0) AS cacheWarmCount,
      COALESCE(SUM(CASE WHEN e.event_type = 'system_event'
        THEN json_extract(e.payload, '$.usage.cost.total') END), 0) AS cacheWarmCost,
      COALESCE(SUM(CASE WHEN e.event_type = 'assistant_message' THEN json_extract(e.payload, '$.usage.input') END), 0) AS input,
      COALESCE(SUM(CASE WHEN e.event_type = 'assistant_message' THEN json_extract(e.payload, '$.usage.output') END), 0) AS output,
      COALESCE(SUM(CASE WHEN e.event_type = 'assistant_message' THEN json_extract(e.payload, '$.usage.cacheRead') END), 0) AS cacheRead,
      COALESCE(SUM(CASE WHEN e.event_type = 'assistant_message' THEN json_extract(e.payload, '$.usage.cacheWrite') END), 0) AS cacheWrite,
      COALESCE(SUM(json_extract(e.payload, '$.usage.cost.total')), 0) AS cost
      FROM agents a LEFT JOIN conversation_event e ON e.conversation_id = a.id
        AND (e.event_type = 'assistant_message' OR (e.event_type = 'system_event'
          AND json_extract(e.payload, '$.subtype') = 'cache_warm'))
      GROUP BY is_own";

/// Usage of the conversation and all descendants.
pub fn usage(db: &Connection, conversation_id: &str) -> Result<ConversationGetUsageResult> {
    const NUMBERS: [&str; 7] = [
        "responseCount",
        "input",
        "output",
        "cacheRead",
        "cacheWrite",
        "cost",
        "cacheWarmCount",
    ];
    let mut own = [0.0f64; 8];
    let mut children = [0.0f64; 8];
    let mut child_count = 0i64;
    let mut any = false;
    let mut statement = db.prepare_cached(USAGE_SQL)?;
    let mut found = statement.query([conversation_id, conversation_id])?;
    while let Some(row) = found.next()? {
        any = true;
        let is_own = row.get::<_, i64>("is_own")? != 0;
        let values = if is_own { &mut own } else { &mut children };
        for (slot, name) in values.iter_mut().zip(NUMBERS) {
            *slot = row.get::<_, f64>(name)?;
        }
        values[7] = row.get::<_, f64>("cacheWarmCost")?;
        if !is_own {
            child_count = row.get("agent_count")?;
        }
    }
    if !any {
        return Err(Error::not_found(format!(
            "Conversation not found: {conversation_id}"
        )));
    }
    let summary = |v: &[f64; 8]| -> Result<ConversationUsageSummary> {
        super::decode(json!({
            "responseCount": v[0] as u64,
            "input": v[1] as u64,
            "output": v[2] as u64,
            "cacheRead": v[3] as u64,
            "cacheWrite": v[4] as u64,
            "totalTokens": (v[1] + v[3] + v[4] + v[2]) as u64,
            "cost": v[5],
            "cacheWarmCount": v[6] as u64,
            "cacheWarmCost": v[7],
        }))
    };
    let total: [f64; 8] = std::array::from_fn(|index| own[index] + children[index]);
    super::decode(json!({
        "own": summary(&own)?,
        "subagents": summary(&children)?,
        "total": summary(&total)?,
        "subagentCount": child_count,
    }))
}
