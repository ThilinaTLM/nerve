//! The frozen migrator (`crates/nerve-storage/migrator`): a Node child that runs the released home steps
//! while this process holds the home lock.
//!
//! One request line goes to its stdin, which stays open: when it ends, the child kills
//! itself, so it never migrates beside the daemon that replaces a dead one. Its stdout
//! carries JSON lines; what else it prints on stderr is logged.

mod progress;

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use crate::StorageError;
use crate::lock::HomeLock;
use progress::ProgressLog;

const REQUIRED_NODE: u32 = 24;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MigrationProgress {
    pub step: String,
    pub description: String,
    pub phase: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<f64>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Operation<'a> {
    Migrate,
    /// Admission and planning only.
    Plan,
    Discard(&'a [String]),
    Rollback,
}

/// Where Node and the bundle are. The server finds both.
#[derive(Debug, Clone)]
pub struct Migrator {
    /// Node 24 or newer.
    pub node: PathBuf,
    /// `migrator/main.js` of the server package.
    pub script: PathBuf,
}

impl Migrator {
    pub(crate) async fn run(
        &self,
        lock: &HomeLock,
        operation: Operation<'_>,
        mut report: impl FnMut(MigrationProgress) + Send,
        cancel: &CancellationToken,
    ) -> Result<(), StorageError> {
        self.require_node().await?;
        let home = lock.home().to_str().ok_or_else(|| {
            StorageError::Migration("The Nerve home path is not valid Unicode.".into())
        })?;
        let request = match operation {
            Operation::Migrate => json!({"op": "migrate", "home": home}),
            Operation::Plan => json!({"op": "migrate", "home": home, "dryRun": true}),
            Operation::Discard(ids) => json!({"op": "discard", "home": home, "ids": ids}),
            Operation::Rollback => json!({"op": "rollback", "home": home}),
        };
        let mut child = command(&self.node)
            .arg(&self.script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| {
                StorageError::Migration(format!("Could not start the migrator: {error}"))
            })?;
        // The pipes were requested above.
        let (Some(mut stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return Err(StorageError::Migration(
                "Could not talk to the migrator.".into(),
            ));
        };
        // Read beside the protocol, or a full pipe would block the child. Ends with it.
        let stray = tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(line) = progress::stray(&line) {
                    tracing::warn!("{line}");
                }
            }
        });
        let mut log = ProgressLog::default();
        // A child that died already is reported by its exit.
        let line = format!("{}\n", nerve_compat::json::stringify_value(&request));
        let _ = stdin.write_all(line.as_bytes()).await;
        let mut lines = BufReader::new(stdout).lines();
        let outcome = loop {
            let line = tokio::select! {
                line = lines.next_line() => line?,
                () = cancel.cancelled() => {
                    child.kill().await?;
                    return Err(StorageError::Cancelled);
                }
            };
            let Some(line) = line else { break None };
            let Ok(message) = nerve_compat::json::parse(&line) else {
                continue;
            };
            match message["type"].as_str() {
                Some("progress") => {
                    if let Ok(step) = MigrationProgress::deserialize(&message["progress"]) {
                        log.progress(Instant::now(), &step);
                        report(step);
                    }
                }
                Some("log") => {
                    if let Some(line) = message["line"].as_str().and_then(progress::notice) {
                        tracing::warn!("{line}");
                    }
                }
                Some("done") => {
                    log.finish(Instant::now());
                    break Some(Ok(()));
                }
                Some("error") => break Some(Err(failure(&message))),
                _ => {}
            }
        };
        // Also a child that answered: the lock is released only once it is gone.
        let status = child.wait().await?;
        drop(stdin);
        let _ = stray.await;
        outcome.unwrap_or_else(|| {
            let code = status
                .code()
                .map_or_else(|| "none".to_owned(), |code| code.to_string());
            Err(StorageError::Migration(format!(
                "Migration worker exited unexpectedly (code {code})."
            )))
        })
    }

    async fn require_node(&self) -> Result<(), StorageError> {
        let missing = |found: &str| {
            StorageError::Migration(format!(
                "Node.js {REQUIRED_NODE} or newer is required to upgrade this Nerve home ({found})."
            ))
        };
        let output = command(&self.node)
            .arg("--version")
            .stdin(Stdio::null())
            .output()
            .await
            .map_err(|error| missing(&format!("could not run {}: {error}", self.node.display())))?;
        let version = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        let major = version
            .strip_prefix('v')
            .and_then(|version| version.split('.').next())
            .and_then(|major| major.parse::<u32>().ok());
        if major.is_none_or(|major| major < REQUIRED_NODE) {
            return Err(missing(&format!("found {version:?}")));
        }
        Ok(())
    }
}

/// Node was a thread of the released server: it must not open a console window on Windows.
fn command(node: &Path) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut command = Command::new(node);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    command
}

fn failure(message: &Value) -> StorageError {
    StorageError::Migration(
        message["message"]
            .as_str()
            .unwrap_or("The migration failed.")
            .to_owned(),
    )
}
