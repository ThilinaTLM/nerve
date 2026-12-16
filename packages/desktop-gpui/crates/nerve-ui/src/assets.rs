//! Embedded assets (icons and fonts) served to GPUI.

use std::borrow::Cow;

use anyhow::Result;
use gpui::{App, AssetSource, SharedString};

const FILES: &[(&str, &[u8])] = &[
    (
        "icons/arrow-up.svg",
        include_bytes!("../../../assets/icons/arrow-up.svg"),
    ),
    (
        "icons/brain.svg",
        include_bytes!("../../../assets/icons/brain.svg"),
    ),
    (
        "icons/check.svg",
        include_bytes!("../../../assets/icons/check.svg"),
    ),
    (
        "icons/chevron-down.svg",
        include_bytes!("../../../assets/icons/chevron-down.svg"),
    ),
    (
        "icons/chevron-right.svg",
        include_bytes!("../../../assets/icons/chevron-right.svg"),
    ),
    (
        "icons/circle.svg",
        include_bytes!("../../../assets/icons/circle.svg"),
    ),
    (
        "icons/circle-alert.svg",
        include_bytes!("../../../assets/icons/circle-alert.svg"),
    ),
    (
        "icons/ellipsis.svg",
        include_bytes!("../../../assets/icons/ellipsis.svg"),
    ),
    (
        "icons/file-text.svg",
        include_bytes!("../../../assets/icons/file-text.svg"),
    ),
    (
        "icons/folder.svg",
        include_bytes!("../../../assets/icons/folder.svg"),
    ),
    (
        "icons/folder-open.svg",
        include_bytes!("../../../assets/icons/folder-open.svg"),
    ),
    (
        "icons/git-branch.svg",
        include_bytes!("../../../assets/icons/git-branch.svg"),
    ),
    (
        "icons/loader-circle.svg",
        include_bytes!("../../../assets/icons/loader-circle.svg"),
    ),
    (
        "icons/message-square.svg",
        include_bytes!("../../../assets/icons/message-square.svg"),
    ),
    (
        "icons/panel-left.svg",
        include_bytes!("../../../assets/icons/panel-left.svg"),
    ),
    (
        "icons/pencil.svg",
        include_bytes!("../../../assets/icons/pencil.svg"),
    ),
    (
        "icons/plus.svg",
        include_bytes!("../../../assets/icons/plus.svg"),
    ),
    (
        "icons/search.svg",
        include_bytes!("../../../assets/icons/search.svg"),
    ),
    (
        "icons/settings.svg",
        include_bytes!("../../../assets/icons/settings.svg"),
    ),
    (
        "icons/square.svg",
        include_bytes!("../../../assets/icons/square.svg"),
    ),
    (
        "icons/terminal.svg",
        include_bytes!("../../../assets/icons/terminal.svg"),
    ),
    (
        "icons/triangle-alert.svg",
        include_bytes!("../../../assets/icons/triangle-alert.svg"),
    ),
    (
        "icons/wrench.svg",
        include_bytes!("../../../assets/icons/wrench.svg"),
    ),
    ("icons/x.svg", include_bytes!("../../../assets/icons/x.svg")),
];

const FONTS: &[&[u8]] = &[
    include_bytes!("../../../assets/fonts/Outfit-Regular.ttf"),
    include_bytes!("../../../assets/fonts/Outfit-Medium.ttf"),
    include_bytes!("../../../assets/fonts/Outfit-SemiBold.ttf"),
];

/// The asset source to pass to `Application::with_assets`.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(FILES
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(FILES
            .iter()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| SharedString::from(*name))
            .collect())
    }
}

/// Registers the bundled fonts with the text system.
/// Registers the bundled fonts and resolves the monospace family.
pub fn load_fonts(cx: &App) -> Result<()> {
    cx.text_system()
        .add_fonts(FONTS.iter().map(|bytes| Cow::Borrowed(*bytes)).collect())?;
    crate::style::resolve_mono_font(cx);
    Ok(())
}
