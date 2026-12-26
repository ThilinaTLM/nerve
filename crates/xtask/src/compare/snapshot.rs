//! What a server left on disk: the files and database of the home, and the
//! project directory.

use std::path::Path;

use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

/// Files that say how a process ran, not what it stored.
fn ignored(path: &str) -> bool {
    path.ends_with(".lock")
        || path.ends_with("-wal")
        || path.ends_with("-shm")
        || path.ends_with("daemon.json")
        || path.ends_with(".tmp")
        || path
            .split('/')
            .any(|part| matches!(part, "logs" | "cache" | ".git"))
}

fn walk(root: &Path, directory: &Path, into: &mut Map<String, Value>) {
    let mut entries: Vec<_> = std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        let relative = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let Ok(metadata) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if ignored(&relative) || relative.ends_with(".sqlite") {
            continue;
        }
        #[cfg(unix)]
        let mode = {
            use std::os::unix::fs::PermissionsExt;
            format!("{:o}", metadata.permissions().mode() & 0o777)
        };
        #[cfg(not(unix))]
        let mode = String::new();
        if metadata.is_dir() {
            into.insert(relative, json!({ "directory": mode }));
            walk(root, &path, into);
        } else if metadata.is_file() {
            let content = content(&relative, &std::fs::read(&path).unwrap_or_default());
            into.insert(relative, json!({ "mode": mode, "content": content }));
        } else {
            into.insert(relative, json!({ "special": mode }));
        }
    }
}

/// JSON by value, other text as text, the rest by hash.
fn content(path: &str, bytes: &[u8]) -> Value {
    // Key material differs every run; its presence and mode are compared.
    if path.starts_with("secrets/") || path.starts_with("tls/") {
        return json!("<secret>");
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return json!(format!("sha256:{:x?}", Sha256::digest(bytes).as_slice()));
    };
    if path.ends_with(".json")
        && let Ok(value) = serde_json::from_str::<Value>(text)
    {
        return value;
    }
    if path.ends_with(".jsonl") {
        return text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap_or_else(|_| json!(line)))
            .collect();
    }
    json!(text)
}

pub fn files(root: &Path) -> Value {
    let mut found = Map::new();
    walk(root, root, &mut found);
    Value::Object(found)
}

fn databases(directory: &Path, into: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(directory).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            databases(&path, into);
        } else if path.extension().is_some_and(|e| e == "sqlite")
            && !ignored(&path.to_string_lossy())
        {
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
                ValueRef::Blob(bytes) => {
                    json!(format!("sha256:{:x?}", Sha256::digest(bytes).as_slice()))
                }
            };
            // `created_at` and its like, as the normalizer names them.
            let key = name
                .strip_suffix("_at")
                .map_or_else(|| name.clone(), |stem| format!("{stem}At"));
            object.insert(key, value);
        }
        found.push(Value::Object(object));
    }
    Ok(found)
}

/// Conversations write their rows independently, so rows are listed per conversation, in the order
/// written. Files hold ids and times of the run, so digest and size of an asset are checked against
/// its file here; the text of the file is compared with the other files.
fn settle_rows(table: &str, rows: &mut [Value], home: &Path) {
    rows.sort_by_cached_key(|row| {
        row["conversation_id"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    });
    if table != "asset" {
        return;
    }
    for row in rows {
        let Some(path) = row["logical_path"].as_str() else {
            continue;
        };
        let Ok(bytes) = std::fs::read(home.join("data").join(path)) else {
            continue;
        };
        let digest: String = Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if row["digest"] == json!(digest) {
            row["digest"] = json!("<digest of the file>");
        }
        if row["byte_length"] == json!(bytes.len()) {
            row["byte_length"] = json!("<size of the file>");
        }
    }
}

/// Schema text and rows of every database in the home.
pub fn database(home: &Path) -> Result<Value, String> {
    let mut paths = Vec::new();
    databases(home, &mut paths);
    paths.sort();
    let mut all = Map::new();
    for path in paths {
        let connection = open(&path)?;
        let fail = |e: rusqlite::Error| format!("{}: {e}", path.display());
        let schema = rows(
            &connection,
            "SELECT type, name, sql FROM sqlite_master ORDER BY type, name",
        )
        .map_err(fail)?;
        let mut tables = Map::new();
        for entry in &schema {
            if let (Some("table"), Some(name)) = (entry["type"].as_str(), entry["name"].as_str()) {
                let sql = format!("SELECT * FROM \"{name}\"");
                let mut found = rows(&connection, &sql).map_err(fail)?;
                settle_rows(name, &mut found, home);
                tables.insert(name.to_owned(), found.into());
            }
        }
        let relative = path
            .strip_prefix(home)
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned();
        all.insert(relative, json!({ "schema": schema, "tables": tables }));
    }
    Ok(Value::Object(all))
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

#[cfg(test)]
#[path = "tests/snapshot.rs"]
mod tests;
