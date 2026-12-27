//! The activity inbox and scratch notes: their operations and what they ask of
//! the rest of the server.

use crate::ws::hub::Hub;
use async_trait::async_trait;
use nerve_contracts::operations::*;
use nerve_contracts::{ApiError, CreateScratchNoteRequest, UpdateScratchNoteRequest};
use nerve_core::Engine;
use nerve_protocol::ports::NoticeSink;
use nerve_protocol::ports::{OperationRegistry, Register, RegisterError};
use nerve_storage::db::rusqlite::{self, Connection};
use nerve_storage::db::{Db, DbError};
use nerve_workspace::ServiceError;
use nerve_workspace::activity::{
    Activities, ConversationIdentity, ConversationIndex, UnreadableConversations,
};
use nerve_workspace::notes::ScratchNotes;
use nerve_workspace::ports::Notices;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::sync::Arc;

fn failed(error: ServiceError) -> ApiError {
    ApiError::new(error.status, error.code, error.message)
}

/// A wire shape built from what the services return.
fn shaped<T: DeserializeOwned>(value: Value) -> Result<T, ApiError> {
    serde_json::from_value(value).map_err(|error| ApiError::internal(error.to_string()))
}

pub fn register(
    registry: &mut dyn OperationRegistry,
    activities: &Activities,
    unreadable: &Arc<UnreadableConversations>,
    notes: &ScratchNotes,
) -> Result<(), RegisterError> {
    macro_rules! on {
        ($operation:ty, $service:ident, $params:ident, $body:expr) => {{
            let held = $service.clone();
            registry.handle::<$operation, _, _>(move |_, $params| {
                let $service = held.clone();
                async move { shaped($body) }
            })?;
        }};
    }
    on!(ActivityList, activities, _params, {
        json!({ "activities": activities.list() })
    });
    on!(ActivityCancel, activities, params, {
        json!(activities.cancel(&params.activity_id).await)
    });
    on!(ActivityRetry, activities, params, {
        json!(activities.retry(&params.activity_id).await)
    });
    on!(ActivityDismiss, activities, params, {
        json!({ "removed": activities.dismiss(&params.activity_id) })
    });
    on!(ActivityClear, activities, _params, {
        json!({ "removed": activities.clear() })
    });
    on!(ActivityDeleteConversation, unreadable, params, {
        let removed = unreadable.delete(&params.conversation_ids).await;
        json!({ "removed": removed.map_err(failed)? })
    });
    on!(ScratchNoteList, notes, params, {
        json!({ "notes": notes.list(&params.project_id).await.map_err(failed)? })
    });
    on!(ScratchNoteCreate, notes, params, {
        let request = CreateScratchNoteRequest {
            title: params.title,
            content: params.content,
        };
        let note = notes.create(&params.project_id, request).await;
        json!({ "note": note.map_err(failed)? })
    });
    on!(ScratchNoteUpdate, notes, params, {
        let request = UpdateScratchNoteRequest {
            title: params.title,
            content: params.content,
        };
        let note = notes.update(&params.project_id, &params.note_id, request);
        json!({ "note": note.await.map_err(failed)? })
    });
    on!(ScratchNoteDelete, notes, params, {
        let removed = notes.remove(&params.project_id, &params.note_id).await;
        removed.map_err(failed)?;
        json!({ "ok": true })
    });
    Ok(())
}

fn read_identity(db: &Connection, id: &str) -> rusqlite::Result<Option<ConversationIdentity>> {
    let mut statement = db.prepare(
        "SELECT c.title, p.id, p.name FROM conversation c \
         JOIN project p ON p.id = c.project_id WHERE c.id = ?",
    )?;
    let mut rows = statement.query_map([id], |row| {
        Ok(ConversationIdentity {
            title: row.get(0)?,
            project_id: row.get(1)?,
            project_name: row.get(2)?,
        })
    })?;
    rows.next().transpose()
}

pub struct WorkspaceNotices(pub Arc<Hub>);

impl Notices for WorkspaceNotices {
    fn publish(&self, kind: &str, data: Value) {
        self.0.publish(kind, data);
    }

    fn publish_ephemeral(&self, kind: &str, data: Value) {
        self.0.publish(kind, data);
    }
}

/// Reads a conversation's identity without the projection that may be failing.
pub struct Conversations {
    pub db: Db,
    pub engine: Engine,
}

fn internal(error: impl std::fmt::Display) -> ServiceError {
    ServiceError::internal(error.to_string())
}

#[async_trait]
impl ConversationIndex for Conversations {
    async fn identity(&self, id: &str) -> Result<Option<ConversationIdentity>, ServiceError> {
        let id = id.to_owned();
        let found = self
            .db
            .call(move |session| Ok::<_, DbError>(read_identity(session.conn(), &id)))
            .await;
        found.map_err(internal)?.map_err(internal)
    }

    async fn delete(&self, id: &str) -> Result<(), ServiceError> {
        self.engine.delete_conversation(id).await.map_err(internal)
    }
}
