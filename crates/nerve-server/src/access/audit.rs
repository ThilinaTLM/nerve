//! Append-only JSONL trail of authentication events, `logs/access-audit.jsonl`.
//! Records name devices and clients, never secrets. Rotates once at 5 MiB.
//! A write failure never affects a request.

use std::path::{Path, PathBuf};

use nerve_contracts::AccessAuditEvent;
use tokio::io::AsyncWriteExt;
use tokio::sync::Mutex;

const MAX_BYTES: u64 = 5 * 1024 * 1024;

pub struct AuditLog {
    path: PathBuf,
    /// Orders appends and clears.
    writing: Mutex<()>,
}

fn rotated(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".1");
    PathBuf::from(name)
}

fn cut(value: &mut Option<String>, max: usize) {
    if let Some(text) = value
        && let Some((index, _)) = text.char_indices().nth(max)
    {
        text.truncate(index);
    }
}

impl AuditLog {
    pub fn new(path: PathBuf) -> Self {
        AuditLog {
            path,
            writing: Mutex::new(()),
        }
    }

    pub async fn record(&self, mut event: AccessAuditEvent) {
        cut(&mut event.user_agent, 200);
        cut(&mut event.detail, 300);
        let _writing = self.writing.lock().await;
        if let Err(error) = self.append(&event).await {
            tracing::warn!(%error, "could not write the access audit log");
        }
    }

    async fn append(&self, event: &AccessAuditEvent) -> std::io::Result<()> {
        if let Some(parent) = self.path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let size = tokio::fs::metadata(&self.path).await.map_or(0, |m| m.len());
        if size >= MAX_BYTES {
            tokio::fs::rename(&self.path, rotated(&self.path)).await?;
        }
        let mut line = nerve_compat::json::stringify(event)?;
        line.push('\n');
        let mut options = tokio::fs::OpenOptions::new();
        options.append(true).create(true);
        #[cfg(unix)]
        options.mode(0o600);
        let mut file = options.open(&self.path).await?;
        file.write_all(line.as_bytes()).await?;
        file.flush().await
    }

    /// Deletes the trail, then records `cleared` so a wiped log is never silent.
    pub async fn clear(&self, cleared: AccessAuditEvent) {
        {
            let _writing = self.writing.lock().await;
            for path in [self.path.clone(), rotated(&self.path)] {
                if let Err(error) = tokio::fs::remove_file(path).await
                    && error.kind() != std::io::ErrorKind::NotFound
                {
                    tracing::warn!(%error, "could not clear the access audit log");
                }
            }
        }
        self.record(cleared).await;
    }

    /// Newest first. Damaged lines are skipped.
    pub async fn recent(&self, limit: usize) -> Vec<AccessAuditEvent> {
        let _writing = self.writing.lock().await;
        let mut events = Vec::new();
        for path in [self.path.clone(), rotated(&self.path)] {
            let text = tokio::fs::read_to_string(path).await.unwrap_or_default();
            for line in text.lines().rev() {
                if events.len() >= limit {
                    return events;
                }
                if let Ok(event) = serde_json::from_str(line) {
                    events.push(event);
                }
            }
        }
        events
    }
}

#[cfg(test)]
#[path = "tests/audit.rs"]
mod tests;
