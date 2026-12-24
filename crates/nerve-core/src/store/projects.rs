use super::rows;
use crate::error::{Error, Result};
use nerve_contracts::Project;
use nerve_storage::db::rusqlite::{self, Connection, Row, params};

fn map(row: &Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: row.get("id")?,
        name: row.get("name")?,
        directory: row.get("directory")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

pub fn get(db: &Connection, id: &str) -> Result<Option<Project>> {
    Ok(rows(db, "SELECT * FROM project WHERE id = ?", [id], map)?.pop())
}

pub fn list(db: &Connection) -> Result<Vec<Project>> {
    rows(db, "SELECT * FROM project ORDER BY name, id", [], map)
}

pub fn insert(db: &Connection, row: &Project) -> Result<()> {
    db.execute(
        "INSERT INTO project (id, name, directory, created_at, updated_at) VALUES (?, ?, ?, ?, ?)",
        params![
            row.id,
            row.name,
            row.directory,
            row.created_at,
            row.updated_at
        ],
    )?;
    Ok(())
}

pub fn update(db: &Connection, row: &Project) -> Result<()> {
    let changed = db.execute(
        "UPDATE project SET name = ?, directory = ?, updated_at = ? WHERE id = ?",
        params![row.name, row.directory, row.updated_at, row.id],
    )?;
    if changed == 0 {
        return Err(Error::not_found(format!("Project not found: {}", row.id)));
    }
    Ok(())
}

pub fn delete(db: &Connection, id: &str) -> Result<()> {
    db.execute("DELETE FROM project WHERE id = ?", [id])?;
    Ok(())
}
