//! The traits of the file and git services, over the rest of the server.

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use nerve_contracts::Project;
use nerve_core::ports::GitRemotes;
use nerve_storage::db::{Db, DbError, rusqlite};
use nerve_workspace::activity::{Activities, Notice};
use nerve_workspace::git::GitService;
use nerve_workspace::git::activity::{GitNotice, GitNoticePort};
use nerve_workspace::ports::Projects;
use serde_json::json;

fn read_projects(db: &rusqlite::Connection, id: Option<&str>) -> rusqlite::Result<Vec<Project>> {
    let mut statement = db.prepare(
        "SELECT id, name, directory, created_at, updated_at FROM project \
         WHERE ?1 IS NULL OR id = ?1 ORDER BY name, id",
    )?;
    let rows = statement.query_map([id], |row| {
        Ok(json!({
            "id": row.get::<_, String>(0)?,
            "name": row.get::<_, String>(1)?,
            "directory": row.get::<_, String>(2)?,
            "createdAt": row.get::<_, String>(3)?,
            "updatedAt": row.get::<_, String>(4)?,
        }))
    })?;
    let mut projects = Vec::new();
    for row in rows {
        projects.extend(serde_json::from_value(row?).ok());
    }
    Ok(projects)
}

/// The registered projects, read from the database at every use.
pub struct StoredProjects(pub Db);

impl StoredProjects {
    fn read(&self, id: Option<String>) -> Vec<Project> {
        let db = &self.0;
        // On a thread of its own: a blocking read may not wait on a runtime thread.
        let read = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    db.blocking_call(move |session| {
                        Ok::<_, DbError>(read_projects(session.conn(), id.as_deref()))
                    })
                })
                .join()
        });
        match read {
            Ok(Ok(Ok(projects))) => projects,
            _ => {
                tracing::warn!("the projects cannot be read");
                Vec::new()
            }
        }
    }
}

impl Projects for StoredProjects {
    fn get(&self, id: &str) -> Option<Project> {
        self.read(Some(id.to_owned())).pop()
    }

    fn list(&self) -> Vec<Project> {
        self.read(None)
    }
}

/// The remotes of a project's own repository.
pub struct Remotes(pub GitService);

#[async_trait]
impl GitRemotes for Remotes {
    async fn remotes(&self, project_id: &str) -> Vec<String> {
        match self.0.project(project_id) {
            Ok(project) => nerve_git::cli::remote_urls(Path::new(&project.directory)).await,
            Err(_) => Vec::new(),
        }
    }
}

/// Read failures as bell notices in the activity inbox.
pub struct InboxNotices(pub Arc<Activities>);

impl GitNoticePort for InboxNotices {
    // The inbox cannot carry the repository scope yet.
    fn report_notice(&self, notice: GitNotice) {
        let notice = Notice {
            id: notice.id,
            kind: notice.kind.to_owned(),
            title: notice.title,
            message: Some(notice.message),
            ..Notice::default()
        };
        if let Err(error) = self.0.report_notice(notice) {
            tracing::warn!(%error, "a git notice was not recorded");
        }
    }

    fn remove_notice(&self, id: &str) {
        self.0.remove_notice(id);
    }
}
