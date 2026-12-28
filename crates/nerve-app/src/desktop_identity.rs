//! How the desktop knows the window is Nerve: its app id and icon.
//!
//! X11 reads the icon from the window (`_NET_WM_ICON`, set from
//! [`window_icon`]) and the app from `WM_CLASS` (the app id). Wayland has no
//! window icon in GPUI; the compositor finds the desktop entry named after
//! the app id (`xdg_toplevel.app_id` → `<app id>.desktop`) and takes its
//! icon. A packaged build ships that entry; an unpackaged one registers its
//! own with [`register_desktop_entry`].

use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The window's app id (Wayland) and `WM_CLASS` (X11). Separate from the
/// Electron app's `io.github.thilinatlm.nerve`, so the two do not group.
pub const APP_ID: &str = "dev.nerve.gpui";

/// The Electron app's icon, so both clients look alike.
const ICON_PNG: &[u8] = include_bytes!("../../../assets/app-icon/256x256.png");

/// The window icon for X11 (`WindowOptions::icon`).
pub fn window_icon() -> Option<Arc<image::RgbaImage>> {
    match image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png) {
        Ok(icon) => Some(Arc::new(icon.into_rgba8())),
        Err(e) => {
            tracing::warn!("decoding the window icon: {e}");
            None
        }
    }
}

/// The desktop entry for the running binary. Hidden from launchers
/// (`NoDisplay`): it only names the app and its icon for the taskbar.
pub fn desktop_entry(exec: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Nerve (GPUI)\n\
         Comment=Nerve's native desktop client\n\
         Exec=\"{}\"\n\
         Icon={APP_ID}\n\
         StartupWMClass={APP_ID}\n\
         Categories=Development;\n\
         NoDisplay=true\n",
        exec.display()
    )
}

/// On Linux, writes the desktop entry and icon into the user's data
/// directory (`$XDG_DATA_HOME`, else `~/.local/share`) unless a system
/// package installed them. Rewrites only what changed; failures are logged.
pub fn register_desktop_entry() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let system = format!("/usr/share/applications/{APP_ID}.desktop");
    if Path::new(&system).exists() {
        return;
    }
    let Some(data) = data_home() else {
        return;
    };
    let Ok(exec) = std::env::current_exe() else {
        return;
    };
    let files = [
        (
            data.join(format!("icons/hicolor/256x256/apps/{APP_ID}.png")),
            ICON_PNG.to_vec(),
        ),
        (
            data.join(format!("applications/{APP_ID}.desktop")),
            desktop_entry(&exec).into_bytes(),
        ),
    ];
    for (path, bytes) in files {
        if std::fs::read(&path).is_ok_and(|current| current == bytes) {
            continue;
        }
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, &bytes));
        if let Err(e) = written {
            tracing::warn!("registering the desktop entry at {}: {e}", path.display());
        }
    }
}

/// The icon in the macOS Dock. Without an app bundle to take one from, the
/// system shows that of a command-line program.
#[cfg(target_os = "macos")]
pub fn set_dock_icon() {
    use objc2::AnyThread as _;
    let Some(thread) = objc2_foundation::MainThreadMarker::new() else {
        return;
    };
    let data = objc2_foundation::NSData::with_bytes(ICON_PNG);
    let image = objc2_app_kit::NSImage::initWithData(objc2_app_kit::NSImage::alloc(), &data);
    if let Some(image) = image {
        let app = objc2_app_kit::NSApplication::sharedApplication(thread);
        // SAFETY: the image is not `None`, which the setter might not take.
        unsafe { app.setApplicationIconImage(Some(&image)) };
    }
}

fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
}
