//! One file per Nerve home, `$NERVE_HOME/gpui/local-storage.json`
//! (`NERVE_GPUI_STORAGE` overrides the path), so dev slots and the real home
//! keep separate state, as Electron's per-profile `localStorage` does.

use std::path::{Path, PathBuf};

pub struct Store(PathBuf);

impl Store {
    pub fn for_home(home: &Path) -> Self {
        Self(storage_path(home))
    }

    pub fn read(&self) -> Option<Vec<u8>> {
        std::fs::read(&self.0).ok()
    }

    pub fn write(&self, bytes: &[u8]) -> Result<(), String> {
        write_atomic(&self.0, bytes).map_err(|e| format!("{}: {e}", self.0.display()))
    }
}

/// The storage file for a Nerve home.
fn storage_path(home: &Path) -> PathBuf {
    std::env::var_os("NERVE_GPUI_STORAGE")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join("gpui").join("local-storage.json"))
}

/// Writes `bytes` to `path` through a temporary file, so a crash mid-write
/// leaves the previous file intact.
pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}
