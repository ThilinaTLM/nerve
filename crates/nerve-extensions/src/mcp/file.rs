//! An `mcp.json` as a document that can be rewritten without losing anything: `mcpServers`
//! and `$schema` only. Port of `mcp-file.ts`.

use super::config;
use serde_json::{Map, Value};
use std::path::Path;

#[derive(Default)]
pub struct Document {
    pub schema: Option<String>,
    /// Raw entries in file order, including invalid ones, which a rewrite keeps.
    pub servers: Map<String, Value>,
}

/// Reads the file for editing. A missing file is an empty document; with problems the file
/// cannot be rewritten without losing content.
pub async fn read(path: &Path) -> (Document, Vec<String>) {
    let text = match tokio::fs::read(path).await {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (Document::default(), Vec::new());
        }
        Err(error) => {
            let problem = format!("cannot be read ({error})");
            return (Document::default(), vec![problem]);
        }
    };
    let parsed = config::parse(path, &text);
    let Ok(Value::Object(mut raw)) = serde_json::from_str::<Value>(&text) else {
        return (Document::default(), parsed.problems);
    };
    let unknown = raw.keys().any(|k| k != "mcpServers" && k != "$schema");
    if unknown || raw.get("mcpServers").is_some_and(|v| !v.is_object()) {
        return (Document::default(), parsed.problems);
    }
    let schema = raw
        .get("$schema")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let servers = match raw.remove("mcpServers") {
        Some(Value::Object(servers)) => servers,
        _ => Map::new(),
    };
    (Document { schema, servers }, Vec::new())
}

/// Sets an entry, keeping its place (and when renamed, the old entry's place).
pub fn with_entry(
    servers: &Map<String, Value>,
    name: &str,
    entry: Value,
    previous_name: Option<&str>,
) -> Map<String, Value> {
    let replaced = previous_name.unwrap_or(name);
    let mut result = Map::new();
    let mut entry = Some(entry);
    for (key, value) in servers {
        if key == replaced {
            if let Some(entry) = entry.take() {
                result.insert(name.to_owned(), entry);
            }
        } else if key != name {
            result.insert(key.clone(), value.clone());
        }
    }
    if let Some(entry) = entry {
        result.insert(name.to_owned(), entry);
    }
    result
}

pub fn without_entry(servers: &Map<String, Value>, name: &str) -> Map<String, Value> {
    servers
        .iter()
        .filter(|(key, _)| *key != name)
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

/// Writes the file atomically, two-space JSON.
pub async fn write(path: &Path, document: &Document) -> std::io::Result<()> {
    let mut body = Map::new();
    if let Some(schema) = document.schema.as_ref().filter(|s| !s.is_empty()) {
        body.insert("$schema".into(), schema.clone().into());
    }
    body.insert("mcpServers".into(), document.servers.clone().into());
    let text = format!("{}\n", nerve_compat::json::stringify_pretty(&body)?);
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    tokio::fs::create_dir_all(parent).await?;
    let temporary = path.with_extension(format!("json.{}.tmp", std::process::id()));
    let mut file = tokio::fs::File::create(&temporary).await?;
    tokio::io::AsyncWriteExt::write_all(&mut file, text.as_bytes()).await?;
    file.sync_all().await?;
    tokio::fs::rename(&temporary, path).await?;
    #[cfg(unix)]
    tokio::fs::File::open(parent).await?.sync_all().await?;
    Ok(())
}
