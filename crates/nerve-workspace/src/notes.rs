//! Scratch notes of a project, in the table `scratch_note`.

use std::sync::Arc;

use nerve_contracts::{
    CreateScratchNoteRequest, ScratchNotesScratchNote as ScratchNote, UpdateScratchNoteRequest,
};
use nerve_storage::db::{Db, DbError};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;

use crate::ServiceError;
use crate::launches::logs::now_iso;
use crate::ports::Notices;

const DEFAULT_TITLE: &str = "Untitled note";
const CHANGED_NOTICE: &str = "scratchNote.changed";
const COLUMNS: &str = "id, project_id, title, content, created_at, updated_at";

enum NoteError {
    Service(ServiceError),
    Database(String),
}

impl From<DbError> for NoteError {
    fn from(error: DbError) -> Self {
        Self::Database(error.to_string())
    }
}

impl From<rusqlite::Error> for NoteError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error.to_string())
    }
}

impl From<NoteError> for ServiceError {
    fn from(error: NoteError) -> Self {
        match error {
            NoteError::Service(error) => error,
            NoteError::Database(message) => Self::internal(message),
        }
    }
}

fn not_found(message: &str) -> NoteError {
    NoteError::Service(ServiceError::internal(message))
}

fn assert_project(connection: &Connection, project: &str) -> Result<(), NoteError> {
    connection
        .query_row("SELECT 1 FROM project WHERE id = ?", [project], |_| Ok(()))
        .optional()?
        .ok_or_else(|| not_found("Project not found"))
}

fn map(row: &Row<'_>) -> rusqlite::Result<ScratchNote> {
    Ok(ScratchNote {
        id: row.get(0)?,
        project_id: row.get(1)?,
        title: row.get(2)?,
        content: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
    })
}

/// The note, when it belongs to the project.
fn note(connection: &Connection, project: &str, id: &str) -> Result<ScratchNote, NoteError> {
    assert_project(connection, project)?;
    let sql = format!("SELECT {COLUMNS} FROM scratch_note WHERE id = ? AND project_id = ?");
    connection
        .query_row(&sql, [id, project], map)
        .optional()?
        .ok_or_else(|| not_found("Scratch note not found"))
}

#[derive(Clone)]
pub struct ScratchNotes {
    db: Arc<Db>,
    notices: Arc<dyn Notices>,
    /// Makes `note_…` ids, as the contracts do.
    new_id: Arc<dyn Fn() -> String + Send + Sync>,
}

impl ScratchNotes {
    pub fn new(
        db: Arc<Db>,
        notices: Arc<dyn Notices>,
        new_id: Arc<dyn Fn() -> String + Send + Sync>,
    ) -> Self {
        Self {
            db,
            notices,
            new_id,
        }
    }

    pub async fn list(&self, project: &str) -> Result<Vec<ScratchNote>, ServiceError> {
        let project = project.to_owned();
        Ok(self
            .db
            .call(move |session| {
                let connection = session.conn();
                assert_project(connection, &project)?;
                let sql = format!(
                    "SELECT {COLUMNS} FROM scratch_note WHERE project_id = ? ORDER BY updated_at DESC, id"
                );
                let mut statement = connection.prepare(&sql)?;
                let notes = statement
                    .query_map([&project], map)?
                    .collect::<Result<Vec<_>, _>>()?;
                Ok::<_, NoteError>(notes)
            })
            .await?)
    }

    fn changed(&self, project: &str) {
        self.notices
            .publish(CHANGED_NOTICE, json!({ "projectId": project }));
    }

    pub async fn create(
        &self,
        project: &str,
        request: CreateScratchNoteRequest,
    ) -> Result<ScratchNote, ServiceError> {
        let now = now_iso();
        let new = ScratchNote {
            id: (self.new_id)(),
            project_id: project.to_owned(),
            title: request.title.unwrap_or_else(|| DEFAULT_TITLE.to_owned()),
            content: request.content.unwrap_or_default(),
            created_at: now.clone(),
            updated_at: now,
        };
        let stored = new.clone();
        self.db
            .call(move |session| {
                let connection = session.conn();
                assert_project(connection, &stored.project_id)?;
                let sql = format!("INSERT INTO scratch_note ({COLUMNS}) VALUES (?, ?, ?, ?, ?, ?)");
                connection.execute(
                    &sql,
                    params![
                        stored.id,
                        stored.project_id,
                        stored.title,
                        stored.content,
                        stored.created_at,
                        stored.updated_at
                    ],
                )?;
                Ok::<_, NoteError>(())
            })
            .await?;
        self.changed(project);
        Ok(new)
    }

    pub async fn update(
        &self,
        project: &str,
        id: &str,
        request: UpdateScratchNoteRequest,
    ) -> Result<ScratchNote, ServiceError> {
        let (owner, id) = (project.to_owned(), id.to_owned());
        let updated =
            self.db
                .call(move |session| {
                    let connection = session.conn();
                    let mut updated = note(connection, &owner, &id)?;
                    if let Some(title) = request.title {
                        updated.title = title;
                    }
                    if let Some(content) = request.content {
                        updated.content = content;
                    }
                    updated.updated_at = now_iso();
                    connection.execute(
                    "UPDATE scratch_note SET title = ?, content = ?, updated_at = ? WHERE id = ?",
                    params![updated.title, updated.content, updated.updated_at, updated.id],
                )?;
                    Ok::<_, NoteError>(updated)
                })
                .await?;
        self.changed(project);
        Ok(updated)
    }

    pub async fn remove(&self, project: &str, id: &str) -> Result<(), ServiceError> {
        let (owner, id) = (project.to_owned(), id.to_owned());
        self.db
            .call(move |session| {
                let connection = session.conn();
                note(connection, &owner, &id)?;
                connection.execute("DELETE FROM scratch_note WHERE id = ?", [&id])?;
                Ok::<_, NoteError>(())
            })
            .await?;
        self.changed(project);
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/notes.rs"]
mod tests;
