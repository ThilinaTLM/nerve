//! The failures the host saw of installed extensions, for `extensions.status(id)`. Port of
//! `extension-catalog/extension-errors.ts`. In memory only, cleared by a reload.

use indexmap::IndexMap;
use serde::Serialize;
use std::sync::Mutex;

/// Most failures kept per extension; the oldest drop first.
const PER_EXTENSION: usize = 20;
/// Most extensions tracked at once; the least recently failed drop first.
const EXTENSIONS: usize = 64;
const MESSAGE: usize = 400;

#[derive(Clone, Debug, Serialize)]
pub struct AgentError {
    /// ISO time.
    pub at: String,
    /// The hook that failed: `run`, `parse`, `authorize`, ...
    pub operation: String,
    /// The `ExtensionError` code or the error name.
    pub code: String,
    pub message: String,
}

#[derive(Debug, Default)]
pub struct ErrorLog(Mutex<IndexMap<String, Vec<AgentError>>>);

fn truncated(text: &str) -> String {
    if nerve_compat::utf16::len(text) <= MESSAGE {
        return text.to_owned();
    }
    let mut units = 0;
    let head: String = text
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= MESSAGE - 1
        })
        .collect();
    format!("{head}\u{2026} [cut at {MESSAGE} characters]")
}

impl ErrorLog {
    pub fn record(&self, id: &str, operation: &str, code: &str, message: &str) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as i64);
        let entry = AgentError {
            at: nerve_compat::date::to_iso_string(now).unwrap_or_default(),
            operation: operation.to_owned(),
            code: code.to_owned(),
            message: truncated(message),
        };
        let mut errors = self.0.lock().expect("errors");
        // Re-inserted, so that the order is least recently failed first.
        let mut list = errors.shift_remove(id).unwrap_or_default();
        list.push(entry);
        let excess = list.len().saturating_sub(PER_EXTENSION);
        list.drain(..excess);
        errors.insert(id.to_owned(), list);
        while errors.len() > EXTENSIONS {
            errors.shift_remove_index(0);
        }
    }

    pub fn recent(&self, id: &str) -> Vec<AgentError> {
        let errors = self.0.lock().expect("errors");
        errors.get(id).cloned().unwrap_or_default()
    }

    /// Without an id, forgets everything.
    pub fn clear(&self, id: Option<&str>) {
        let mut errors = self.0.lock().expect("errors");
        match id {
            Some(id) => {
                errors.shift_remove(id);
            }
            None => errors.clear(),
        }
    }
}
