//! Each server's `tools/list` result, kept in memory and in `<cache>/<sha256(key)>.json` so
//! that a search can answer without starting the server, even after a restart. A changed entry
//! gets a fresh index; a missing, unreadable or corrupt file is a miss. Port of
//! `mcp-tool-index.ts`.

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

pub struct ToolIndex {
    directory: PathBuf,
    memory: Mutex<HashMap<String, Vec<Value>>>,
    writes: AtomicU64,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn sha256_hex(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

impl ToolIndex {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            memory: Mutex::default(),
            writes: AtomicU64::new(0),
        }
    }

    fn file(&self, key: &str) -> PathBuf {
        self.directory.join(format!("{}.json", sha256_hex(key)))
    }

    pub async fn get(&self, key: &str) -> Option<Vec<Value>> {
        if let Some(tools) = self.memory.lock().expect("index").get(key) {
            return Some(tools.clone());
        }
        let text = tokio::fs::read_to_string(self.file(key)).await.ok()?;
        let Ok(Value::Array(tools)) = serde_json::from_str(&text) else {
            return None;
        };
        let mut memory = self.memory.lock().expect("index");
        memory.insert(key.to_owned(), tools.clone());
        Some(tools)
    }

    pub async fn set(&self, key: &str, tools: &[Value]) -> std::io::Result<()> {
        self.memory
            .lock()
            .expect("index")
            .insert(key.to_owned(), tools.to_vec());
        let text = nerve_compat::json::stringify(tools)?;
        tokio::fs::create_dir_all(&self.directory).await?;
        let file = self.file(key);
        let number = self.writes.fetch_add(1, Ordering::Relaxed);
        let temporary = file.with_extension(format!("{}.{number}.tmp", std::process::id()));
        tokio::fs::write(&temporary, text).await?;
        tokio::fs::rename(&temporary, &file).await
    }

    pub async fn delete(&self, key: &str) {
        self.memory.lock().expect("index").remove(key);
        // Missing is deleted.
        let _ = tokio::fs::remove_file(self.file(key)).await;
    }
}
