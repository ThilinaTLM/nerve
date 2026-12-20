//! Actions that can only happen on the machine running this client: opening
//! a project path in the default app and showing it in the file manager.
//!
//! Project paths name files on the daemon's machine. When the daemon runs
//! elsewhere these paths do not exist here, so every such action goes through
//! this module: the one place to hide or disable them when the daemon is not
//! local. Everything else touching project files must use daemon operations.

use std::path::Path;

use gpui::App;

/// Opens `path` with the system's default application.
pub fn open_with_default_app(path: &Path, cx: &App) {
    cx.open_with_system(path);
}

/// Shows `path` in the system file manager.
pub fn show_in_file_manager(path: &Path, cx: &App) {
    cx.reveal_path(path);
}
