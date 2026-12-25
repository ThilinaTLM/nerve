//! Which extensions there are.

use crate::host::{Extension, builtins};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

/// The built-in extensions and the installed ones.
pub struct Catalog {
    builtins: Vec<Arc<Extension>>,
    /// Installed extensions that may run, each with its project folder (`None`: a user one).
    installed: RwLock<Vec<(Option<String>, Arc<Extension>)>>,
    generation: AtomicU64,
}

impl Catalog {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            builtins: builtins()?,
            installed: RwLock::default(),
            generation: AtomicU64::new(0),
        })
    }

    /// The extensions that run in a project: built-in, user, then project ones.
    pub fn active(&self, project_dir: Option<&Path>) -> Vec<Arc<Extension>> {
        let project = project_dir.map(|dir| dir.to_string_lossy().into_owned());
        let mut all = self.builtins.clone();
        let installed = self.installed.read().expect("installed");
        all.extend(
            installed
                .iter()
                .filter(|(dir, _)| dir.is_none() || *dir == project)
                .map(|(_, extension)| extension.clone()),
        );
        all
    }

    /// Raised by consent, reload and switch changes.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// Call after consent, a reload or a switch change.
    pub fn changed(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }
}
