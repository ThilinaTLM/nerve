//! Where the files shipped beside the binary are.

use std::path::PathBuf;

/// The server package: `NERVE_ASSETS_DIR`, else the directory of this program.
#[derive(Debug, Clone)]
pub struct Assets(PathBuf);

impl Assets {
    pub fn locate(configured: Option<std::ffi::OsString>) -> Self {
        let root = configured
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                let program = std::env::current_exe().ok()?;
                program.parent().map(PathBuf::from)
            })
            .unwrap_or_default();
        Assets(root)
    }

    pub fn migrator(&self) -> PathBuf {
        self.0.join("migrator").join("main.js")
    }

    pub fn skills(&self) -> PathBuf {
        self.0.join("skills")
    }

    pub fn sandbox(&self) -> PathBuf {
        self.0.join("sandbox")
    }

    pub fn pi_sidecar(&self) -> PathBuf {
        self.0.join("pi-sidecar")
    }

    /// The browser client, when the package or `NERVE_WEB_DIST` has one.
    pub fn web(&self) -> Option<PathBuf> {
        let root = std::env::var_os("NERVE_WEB_DIST")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.0.join("web"));
        root.is_dir().then_some(root)
    }
}
