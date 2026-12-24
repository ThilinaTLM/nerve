use super::{rows, text_of};
use crate::error::Result;
use nerve_contracts::{ConversationReference, ConversationReferenceRelationship};
use nerve_storage::db::rusqlite::{Connection, params};
use std::collections::HashMap;

/// `^([^/]+)/([^/]+/[^#]+)#(\d+)$`: host, owner and repository, number.
fn github_key(key: &str) -> Option<(&str, &str, &str)> {
    let (host, rest) = key.split_once('/')?;
    let (container, number) = rest.rsplit_once('#')?;
    let (owner, repository) = container.split_once('/')?;
    let valid = !host.is_empty()
        && !owner.is_empty()
        && !repository.is_empty()
        && !repository.contains('#')
        && !number.is_empty()
        && number.bytes().all(|byte| byte.is_ascii_digit());
    valid.then_some((host, container, number))
}

/// Display fields are derived from provider identity, not duplicated in SQL.
pub fn from_key(
    provider: &str,
    resource_key: &str,
    kind: &str,
    relationship: ConversationReferenceRelationship,
) -> ConversationReference {
    let github = (provider == "github")
        .then(|| github_key(resource_key))
        .flatten();
    let path = if kind == "pull_request" {
        "pull"
    } else {
        "issues"
    };
    ConversationReference {
        provider: provider.to_owned(),
        resource_key: resource_key.to_owned(),
        kind: kind.to_owned(),
        relationship,
        url: github
            .map(|(host, container, number)| format!("https://{host}/{container}/{path}/{number}")),
        container: github.map_or(resource_key, |found| found.1).to_owned(),
        identifier: github.map_or(resource_key, |found| found.2).to_owned(),
    }
}

/// Only upgrades: `referenced` to `created`, an `unknown` kind to a known one. Returns
/// whether anything changed.
pub fn upsert(
    db: &Connection,
    conversation_id: &str,
    reference: &ConversationReference,
    source_event_id: &str,
    created_at: &str,
) -> Result<bool> {
    let changed = db.execute(
        "INSERT INTO conversation_reference
      (conversation_id, provider, resource_key, kind, relationship, source_event_id, created_at)
      VALUES (?, ?, ?, ?, ?, ?, ?)
      ON CONFLICT(conversation_id, provider, resource_key) DO UPDATE SET
        relationship = CASE WHEN excluded.relationship = 'created' THEN 'created' ELSE conversation_reference.relationship END,
        kind = CASE WHEN conversation_reference.kind = 'unknown' THEN excluded.kind ELSE conversation_reference.kind END,
        source_event_id = excluded.source_event_id
      WHERE (conversation_reference.relationship = 'referenced' AND excluded.relationship = 'created')
        OR (conversation_reference.kind = 'unknown' AND excluded.kind != 'unknown')",
        params![
            conversation_id,
            reference.provider,
            reference.resource_key,
            reference.kind,
            text_of(&reference.relationship)?,
            source_event_id,
            created_at
        ],
    )?;
    Ok(changed > 0)
}

/// Created references first, then by age.
pub fn load(
    db: &Connection,
    conversation_ids: &[String],
) -> Result<HashMap<String, Vec<ConversationReference>>> {
    let mut result = HashMap::<String, Vec<ConversationReference>>::new();
    if conversation_ids.is_empty() {
        return Ok(result);
    }
    let found = rows(
        db,
        "SELECT r.* FROM conversation_reference r
      WHERE r.conversation_id IN (SELECT value FROM json_each(?))
      ORDER BY CASE r.relationship WHEN 'created' THEN 0 ELSE 1 END, r.created_at, r.rowid",
        [super::stringify(conversation_ids)?],
        |row| {
            Ok((
                row.get::<_, String>("conversation_id")?,
                row.get::<_, String>("provider")?,
                row.get::<_, String>("resource_key")?,
                row.get::<_, String>("kind")?,
                row.get::<_, String>("relationship")?,
            ))
        },
    )?;
    for (id, provider, key, kind, relationship) in found {
        let relationship = super::decode(relationship.into())?;
        result
            .entry(id)
            .or_default()
            .push(from_key(&provider, &key, &kind, relationship));
    }
    Ok(result)
}

/// Copies the references whose source event was copied; `event_ids` maps old to new.
pub fn copy(
    db: &Connection,
    source_id: &str,
    target_id: &str,
    event_ids: &HashMap<String, String>,
) -> Result<()> {
    let found = rows(
        db,
        "SELECT * FROM conversation_reference WHERE conversation_id = ?",
        [source_id],
        |row| {
            Ok((
                row.get::<_, String>("source_event_id")?,
                row.get::<_, String>("provider")?,
                row.get::<_, String>("resource_key")?,
                row.get::<_, String>("kind")?,
                row.get::<_, String>("relationship")?,
                row.get::<_, String>("created_at")?,
            ))
        },
    )?;
    for (source_event, provider, key, kind, relationship, created_at) in found {
        let Some(event_id) = event_ids.get(&source_event) else {
            continue;
        };
        db.execute(
            "INSERT INTO conversation_reference
      (conversation_id, provider, resource_key, kind, relationship, source_event_id, created_at)
      VALUES (?, ?, ?, ?, ?, ?, ?)",
            params![
                target_id,
                provider,
                key,
                kind,
                relationship,
                event_id,
                created_at
            ],
        )?;
    }
    Ok(())
}
