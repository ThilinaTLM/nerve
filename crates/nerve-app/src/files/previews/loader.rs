//! How a rendered view gets bytes it does not own (a Markdown file's
//! images). The host backs it with the daemon's `/api/filesystem/media`, so
//! nothing reads the client's disk and a remote daemon works the same.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{App, Task};

pub trait ResourceLoader {
    /// The bytes of the project file at `path` (project-relative,
    /// `/`-separated, as [`resolve_relative`](super::resolve_relative) gives
    /// it).
    fn load(&self, path: &str, cx: &mut App) -> Task<anyhow::Result<Arc<[u8]>>>;

    /// The bytes of the badge at a web address (`contracts::badge`), the only
    /// pictures that do not come from the project.
    fn load_badge(&self, address: &str, cx: &mut App) -> Task<anyhow::Result<Arc<[u8]>>>;
}

pub type SharedLoader = Rc<dyn ResourceLoader>;
