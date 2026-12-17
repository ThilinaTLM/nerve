use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

/// Where and how to reach a daemon: from `<home>/daemon.json` and the local
/// token in `<home>/secrets/daemon-token`.
#[derive(Clone, Debug)]
pub struct DaemonTarget {
    pub home: PathBuf,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DaemonFile {
    pub port: u16,
    pub data_dir: String,
}

impl DaemonTarget {
    pub fn new(home: impl Into<PathBuf>) -> Self {
        Self { home: home.into() }
    }

    pub(crate) fn read_daemon_file(&self) -> Result<DaemonFile> {
        let path = self.home.join("daemon.json");
        let text = std::fs::read_to_string(&path).with_context(|| {
            format!(
                "no daemon is running for {} (missing {})",
                self.home.display(),
                path.display()
            )
        })?;
        serde_json::from_str(&text).with_context(|| format!("invalid {}", path.display()))
    }

    /// Re-read on every connect: the daemon rotates the token.
    pub(crate) fn read_token(&self) -> Result<String> {
        let path = self.home.join("secrets").join("daemon-token");
        let token = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        Ok(token.trim().to_string())
    }
}

/// `$NERVE_HOME`, else `~/.nerve`.
pub fn default_home() -> PathBuf {
    if let Some(home) = std::env::var_os("NERVE_HOME") {
        return PathBuf::from(home);
    }
    dirs::home_dir()
        .unwrap_or_else(|| Path::new(".").to_path_buf())
        .join(".nerve")
}
