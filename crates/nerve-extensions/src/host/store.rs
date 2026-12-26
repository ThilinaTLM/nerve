//! `ctx.store`: one JSON file per key under `<root>/<extension>/<project>/`. Port of
//! `core-host/extensions/extension-store`.

use super::error::{ErrorCode, ExtensionError};
use nerve_compat::json::WholeNumber as _;
use nerve_compat::{date, json as compat_json};
use serde_json::{Value, json};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use tokio::sync::Mutex;

pub const MAX_KEY_LENGTH: usize = 128;
pub const MAX_VALUE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_PROJECT_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_KEYS: usize = 1000;

const SUFFIX: &str = ".json";

pub struct ExtensionStore {
    root: PathBuf,
    project_exists: Box<dyn Fn(&str) -> bool + Send + Sync>,
    /// Changes of one store never overlap; one lock serves all, as writes are small.
    writes: Mutex<()>,
}

#[derive(Clone, Copy)]
pub struct Scope<'a> {
    pub extension_id: &'a str,
    pub project_id: &'a str,
}

fn io(error: std::io::Error) -> ExtensionError {
    ExtensionError::plain(error.to_string())
}

fn checked_key(key: &str) -> Result<(), ExtensionError> {
    let plain = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    if key.len() > MAX_KEY_LENGTH {
        return Err(ExtensionError::bad(format!(
            "Too big: expected string to have <={MAX_KEY_LENGTH} characters"
        )));
    }
    if key.is_empty() || key.starts_with('.') || !key.chars().all(plain) {
        return Err(ExtensionError::bad(
            "key may hold only letters, digits, '.', '_' and '-', and must not start with '.'",
        ));
    }
    Ok(())
}

async fn read_stored(file: &Path) -> Result<Option<Value>, ExtensionError> {
    let text = match tokio::fs::read(file).await {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(io(error)),
    };
    let parsed: Option<Value> =
        nerve_compat::json::parse(&nerve_compat::text::decode_utf8(&text)).ok();
    Ok(parsed.filter(|p| p["revision"].whole_u64().is_some() && p.get("value").is_some()))
}

fn revision_of(stored: Option<&Value>) -> u64 {
    stored.and_then(|s| s["revision"].whole_u64()).unwrap_or(0)
}

fn check_revision(
    key: &str,
    current: Option<&Value>,
    expected: Option<u64>,
) -> Result<(), ExtensionError> {
    let at = revision_of(current);
    match expected {
        Some(expected) if expected != at => Err(ExtensionError::new(
            ErrorCode::Conflict,
            format!("Key '{key}' is at revision {at}, not {expected}."),
        )),
        _ => Ok(()),
    }
}

async fn stored_keys(dir: &Path) -> Vec<String> {
    let mut keys = Vec::new();
    if let Ok(mut entries) = tokio::fs::read_dir(dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(key) = name.strip_suffix(SUFFIX)
                && !name.starts_with('.')
            {
                keys.push(key.to_owned());
            }
        }
    }
    keys.sort();
    keys
}

impl ExtensionStore {
    pub fn new(
        root: PathBuf,
        project_exists: impl Fn(&str) -> bool + Send + Sync + 'static,
    ) -> Self {
        Self {
            root,
            project_exists: Box::new(project_exists),
            writes: Mutex::new(()),
        }
    }

    fn dir(&self, scope: Scope<'_>) -> Result<PathBuf, ExtensionError> {
        let id = scope.extension_id;
        let kebab = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if id.is_empty() || !id.chars().all(kebab) {
            return Err(ExtensionError::bad("Invalid extension id."));
        }
        let project = scope.project_id;
        let safe = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
        if project.is_empty() || project.len() > 128 || !project.chars().all(safe) {
            return Err(ExtensionError::bad("Invalid project id."));
        }
        if !(self.project_exists)(project) {
            return Err(ExtensionError::new(
                ErrorCode::NotFound,
                "The project does not exist.",
            ));
        }
        Ok(self.root.join(id).join(project))
    }

    /// Removes what every extension stored for a deleted project.
    pub async fn delete_project(&self, project_id: &str) -> std::io::Result<()> {
        let safe = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
        if project_id.is_empty() || !project_id.chars().all(safe) {
            return Ok(());
        }
        let _one = self.writes.lock().await;
        let mut extensions = match tokio::fs::read_dir(&self.root).await {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        while let Some(extension) = extensions.next_entry().await? {
            match tokio::fs::remove_dir_all(extension.path().join(project_id)).await {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        Ok(())
    }

    /// `{ value, revision }`, `None` without the key.
    pub async fn get(&self, scope: Scope<'_>, key: &str) -> Result<Option<Value>, ExtensionError> {
        let dir = self.dir(scope)?;
        checked_key(key)?;
        let stored = read_stored(&dir.join(format!("{key}{SUFFIX}"))).await?;
        Ok(stored.map(|s| json!({ "value": s["value"], "revision": s["revision"] })))
    }

    pub async fn set(
        &self,
        scope: Scope<'_>,
        key: &str,
        value: &Value,
        if_revision: Option<u64>,
    ) -> Result<u64, ExtensionError> {
        checked_key(key)?;
        let text = compat_json::stringify_value(value);
        if text.len() > MAX_VALUE_BYTES {
            return Err(ExtensionError::bad(format!(
                "The value is larger than {MAX_VALUE_BYTES} bytes."
            )));
        }
        let dir = self.dir(scope)?;
        let _writing = self.writes.lock().await;
        let file = dir.join(format!("{key}{SUFFIX}"));
        let current = read_stored(&file).await?;
        check_revision(key, current.as_ref(), if_revision)?;
        self.check_room(&dir, key, text.len() as u64).await?;
        let next = revision_of(current.as_ref()) + 1;
        tokio::fs::create_dir_all(&dir).await.map_err(io)?;
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let now =
            date::to_iso_string(since.map_or(0, |t| t.as_millis() as i64)).unwrap_or_default();
        let body = format!("{{\"revision\":{next},\"updatedAt\":\"{now}\",\"value\":{text}}}");
        let temp = dir.join(format!(".{key}.tmp"));
        tokio::fs::write(&temp, body).await.map_err(io)?;
        tokio::fs::rename(&temp, &file).await.map_err(io)?;
        Ok(next)
    }

    pub async fn delete(
        &self,
        scope: Scope<'_>,
        key: &str,
        if_revision: Option<u64>,
    ) -> Result<(), ExtensionError> {
        checked_key(key)?;
        let dir = self.dir(scope)?;
        let _writing = self.writes.lock().await;
        let file = dir.join(format!("{key}{SUFFIX}"));
        let current = read_stored(&file).await?;
        check_revision(key, current.as_ref(), if_revision)?;
        if current.is_some() {
            tokio::fs::remove_file(&file).await.map_err(io)?;
        }
        Ok(())
    }

    /// `[{ key, revision, size }]`.
    pub async fn keys(&self, scope: Scope<'_>, prefix: &str) -> Result<Vec<Value>, ExtensionError> {
        let dir = self.dir(scope)?;
        let mut keys = Vec::new();
        for key in stored_keys(&dir).await {
            if !key.starts_with(prefix) {
                continue;
            }
            if let Some(stored) = read_stored(&dir.join(format!("{key}{SUFFIX}"))).await? {
                let size = compat_json::stringify_value(&stored["value"]).len();
                keys.push(json!({ "key": key, "revision": stored["revision"], "size": size }));
            }
        }
        Ok(keys)
    }

    async fn check_room(&self, dir: &Path, key: &str, bytes: u64) -> Result<(), ExtensionError> {
        let keys = stored_keys(dir).await;
        if !keys.iter().any(|k| k == key) && keys.len() >= MAX_KEYS {
            return Err(ExtensionError::bad(format!(
                "The store already holds {MAX_KEYS} keys; delete some first."
            )));
        }
        let mut total = bytes;
        for other in keys.iter().filter(|k| *k != key) {
            let file = dir.join(format!("{other}{SUFFIX}"));
            total += tokio::fs::metadata(file).await.map_or(0, |m| m.len());
        }
        if total > MAX_PROJECT_BYTES {
            return Err(ExtensionError::bad(format!(
                "The store would exceed {MAX_PROJECT_BYTES} bytes for this project; delete some keys first."
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/store.rs"]
mod tests;
