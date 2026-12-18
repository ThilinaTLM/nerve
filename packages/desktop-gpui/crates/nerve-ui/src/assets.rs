//! Embedded assets (icons and fonts) served to GPUI.

use std::borrow::Cow;

use anyhow::Result;
use gpui::{App, AssetSource, SharedString};

use crate::icon::ICON_FILES;

const FONTS: &[&[u8]] = &[
    include_bytes!("../../../assets/fonts/Outfit-Regular.ttf"),
    include_bytes!("../../../assets/fonts/Outfit-Medium.ttf"),
    include_bytes!("../../../assets/fonts/Outfit-SemiBold.ttf"),
    // Slanted copies (scripts/slant-outfit.py): Outfit has no italic design.
    include_bytes!("../../../assets/fonts/Outfit-Italic.ttf"),
    include_bytes!("../../../assets/fonts/Outfit-MediumItalic.ttf"),
    include_bytes!("../../../assets/fonts/Outfit-SemiBoldItalic.ttf"),
];

/// The asset source to pass to `Application::with_assets`.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(ICON_FILES
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICON_FILES
            .iter()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| SharedString::from(*name))
            .collect())
    }
}

/// Registers the bundled fonts and resolves the monospace family.
pub fn load_fonts(cx: &App) -> Result<()> {
    cx.text_system()
        .add_fonts(FONTS.iter().map(|bytes| Cow::Borrowed(*bytes)).collect())?;
    crate::style::resolve_mono_font(cx);
    Ok(())
}
