//! Actions that can only happen on the machine running this client: opening
//! a project path in the default app and showing it in the file manager.
//!
//! Project paths name files on the daemon's machine. When the daemon runs
//! elsewhere these paths do not exist here, so every such action goes through
//! this module: the one place to hide or disable them when the daemon is not
//! local. Everything else touching project files must use daemon operations.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::App;

use super::paths::native;
use crate::capabilities::capabilities;

/// Opens `path` with the system's default application.
pub fn open_with_default_app(path: &Path, cx: &App) {
    cx.open_with_system(&native_path(path));
}

/// Shows `path` in the system file manager.
pub fn show_in_file_manager(path: &Path, cx: &App) {
    cx.reveal_path(&native_path(path));
}

/// [`native`] for a path of this machine.
fn native_path(path: &Path) -> PathBuf {
    path.to_str()
        .map_or_else(|| path.to_path_buf(), |text| native(text).into())
}

static REMOTE: AtomicBool = AtomicBool::new(false);

/// Says once, at the start, that the daemon is on another machine.
pub fn set_daemon_remote() {
    REMOTE.store(true, Ordering::Relaxed);
}

/// Whether the daemon runs on this machine, so project paths exist here.
/// Never in a browser, which cannot open local paths, nor with `--connect`.
/// `NERVE_GPUI_FORCE_REMOTE=1` says no too, to exercise the remote behaviour
/// with a local daemon.
pub fn daemon_is_local() -> bool {
    capabilities().local_files
        && !REMOTE.load(Ordering::Relaxed)
        && std::env::var_os("NERVE_GPUI_FORCE_REMOTE").is_none()
}

/// The per-session directory of downloaded copies; removed on quit.
fn copies_dir() -> &'static PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| std::env::temp_dir().join(format!("nerve-copies-{}", std::process::id())))
}

/// Writes `bytes` as a copy named `name` in the session's temporary
/// directory and opens it with the default app. Edits to a copy do not
/// reach the project.
pub fn open_copy(name: &str, bytes: &[u8], cx: &App) -> std::io::Result<()> {
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = copies_dir().join(n.to_string());
    std::fs::create_dir_all(&dir)?;
    let name = Path::new(name)
        .file_name()
        .map_or_else(|| "file".into(), |n| n.to_os_string());
    let path = dir.join(name);
    std::fs::write(&path, bytes)?;
    open_with_default_app(&path, cx);
    Ok(())
}

/// Removes the downloaded copies (on quit).
pub fn remove_copies() {
    let _ = std::fs::remove_dir_all(copies_dir());
}
