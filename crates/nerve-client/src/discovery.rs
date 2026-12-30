use std::path::Path;
#[cfg(not(target_family = "wasm"))]
use std::path::PathBuf;

#[cfg(not(target_family = "wasm"))]
use anyhow::{Context, Result};
#[cfg(not(target_family = "wasm"))]
use serde::Deserialize;

/// Where and how to reach a daemon.
#[derive(Clone, Debug)]
pub enum DaemonTarget {
    /// The daemon of a Nerve home on this machine: its port from
    /// `<home>/daemon.json` and the local token in
    /// `<home>/secrets/daemon-token`.
    #[cfg(not(target_family = "wasm"))]
    Home(PathBuf),
    /// A daemon on another machine ([`connect_remote`](crate::connect_remote)).
    #[cfg(not(target_family = "wasm"))]
    Server(std::sync::Arc<crate::remote::RemoteServer>),
    /// The daemon at this origin, for example `https://host:3748`. The page
    /// signed in to it and stored the credential (`web::credential`).
    #[cfg(target_family = "wasm")]
    Server(std::sync::Arc<str>),
}

impl DaemonTarget {
    /// Whether only this app reaches the daemon at its address: no browser does.
    pub fn is_iroh(&self) -> bool {
        #[cfg(not(target_family = "wasm"))]
        return self.link().is_some();
        #[cfg(target_family = "wasm")]
        false
    }

    /// The daemon's home directory, when it is on this machine.
    pub fn home(&self) -> Option<&Path> {
        match self {
            #[cfg(not(target_family = "wasm"))]
            Self::Home(home) => Some(home),
            Self::Server(_) => None,
        }
    }
}

#[cfg(not(target_family = "wasm"))]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DaemonFile {
    pub port: u16,
    pub data_dir: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub host: String,
    /// Present when mobile HTTPS listens.
    #[serde(default)]
    pub mobile_https: Option<serde_json::Value>,
}

#[cfg(not(target_family = "wasm"))]
impl DaemonTarget {
    pub fn new(home: impl Into<PathBuf>) -> Self {
        Self::Home(home.into())
    }

    /// For what only runs with a daemon of this machine: starting and
    /// watching it.
    pub(crate) fn local_home(&self) -> &Path {
        self.home().expect("a daemon of a home on this machine")
    }

    /// The iroh connection to a remote daemon that is reached that way.
    pub(crate) fn link(&self) -> Option<&std::sync::Arc<nerve_iroh::Link>> {
        match self {
            Self::Home(_) => None,
            Self::Server(remote) => remote.link(),
        }
    }

    pub(crate) fn read_daemon_file(&self) -> Result<DaemonFile> {
        let path = self.local_home().join("daemon.json");
        let text = std::fs::read_to_string(&path).with_context(|| {
            format!(
                "no daemon is running for {} (missing {})",
                self.local_home().display(),
                path.display()
            )
        })?;
        serde_json::from_str(&text).with_context(|| format!("invalid {}", path.display()))
    }

    /// Re-read on every connect: the daemon rotates the token.
    pub(crate) fn read_token(&self) -> Result<String> {
        let path = self.local_home().join("secrets").join("daemon-token");
        let token = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        Ok(token.trim().to_string())
    }
}

#[cfg(not(target_family = "wasm"))]
/// `$NERVE_HOME`, else `~/.nerve`.
pub fn default_home() -> PathBuf {
    if let Some(home) = std::env::var_os("NERVE_HOME") {
        return PathBuf::from(home);
    }
    dirs::home_dir()
        .unwrap_or_else(|| Path::new(".").to_path_buf())
        .join(".nerve")
}
