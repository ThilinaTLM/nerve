//! The servers this phone is paired with and the one used last, in a file.
//! Their credentials are in the Android keystore's care.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
struct Stored {
    servers: Vec<String>,
    last: Option<String>,
}

pub struct KnownServers {
    path: PathBuf,
    stored: Stored,
}

impl KnownServers {
    pub fn load(path: PathBuf) -> Self {
        let stored = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self { path, stored }
    }

    pub fn all(&self) -> &[String] {
        &self.stored.servers
    }

    pub fn last(&self) -> Option<&str> {
        self.stored.last.as_deref()
    }

    pub fn add(&mut self, origin: &str) {
        if let Err(ix) = self
            .stored
            .servers
            .binary_search_by(|s| s.as_str().cmp(origin))
        {
            self.stored.servers.insert(ix, origin.to_string());
        }
        self.save();
    }

    /// The server to connect to when the app starts; without one it asks.
    pub fn set_last(&mut self, origin: Option<&str>) {
        self.stored.last = origin.map(str::to_string);
        self.save();
    }

    pub fn forget(&mut self, origin: &str) {
        self.stored.servers.retain(|s| s != origin);
        self.save();
    }

    fn save(&self) {
        let written = serde_json::to_vec(&self.stored)
            .map_err(std::io::Error::from)
            .and_then(|bytes| std::fs::write(&self.path, bytes));
        if let Err(e) = written {
            tracing::warn!("remembering the servers: {e}");
        }
    }
}
