//! Reads the databases of a server's home.

use std::path::Path;

use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use serde_json::{Map, Value, json};

fn databases(directory: &Path, into: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(directory).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            databases(&path, into);
        } else if path.extension().is_some_and(|e| e == "sqlite") {
            into.push(path);
        }
    }
}

fn open(path: &Path) -> Result<Connection, String> {
    // Read and write, so that a WAL left by a killed server is visible.
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn rows(connection: &Connection, sql: &str) -> Result<Vec<Value>, rusqlite::Error> {
    let mut statement = connection.prepare(sql)?;
    let names: Vec<String> = statement.column_names().map(ToString::to_string).collect();
    let mut found = Vec::new();
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let mut object = Map::new();
        for (index, name) in names.iter().enumerate() {
            let value = match row.get_ref(index)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(number) => json!(number),
                ValueRef::Real(number) => json!(number),
                ValueRef::Text(text) => {
                    let text = String::from_utf8_lossy(text);
                    match serde_json::from_str::<Value>(&text) {
                        Ok(value) if value.is_object() || value.is_array() => value,
                        _ => json!(text),
                    }
                }
                ValueRef::Blob(bytes) => json!(format!("<{} bytes>", bytes.len())),
            };
            object.insert(name.clone(), value);
        }
        found.push(Value::Object(object));
    }
    Ok(found)
}

/// Rows of one query, for `wait: { db }`.
pub fn query(home: &Path, sql: &str) -> Vec<Value> {
    let mut paths = Vec::new();
    databases(home, &mut paths);
    paths
        .iter()
        .filter_map(|path| open(path).ok())
        .find_map(|connection| rows(&connection, sql).ok())
        .unwrap_or_default()
}
