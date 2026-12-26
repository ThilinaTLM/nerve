//! Embedded assets (icons and fonts) served to GPUI.

use std::borrow::Cow;

use anyhow::Result;
use gpui::{App, AssetSource, SharedString};

use crate::icon::ICON_FILES;

const FONTS: &[&[u8]] = &[
    include_bytes!("../../../assets/fonts/Outfit-Regular.ttf"),
    include_bytes!("../../../assets/fonts/Outfit-Medium.ttf"),
    include_bytes!("../../../assets/fonts/Outfit-SemiBold.ttf"),
    // Slanted copies (js/tools/slant-outfit.py): Outfit has no italic design.
    include_bytes!("../../../assets/fonts/Outfit-Italic.ttf"),
    include_bytes!("../../../assets/fonts/Outfit-MediumItalic.ttf"),
    include_bytes!("../../../assets/fonts/Outfit-SemiBoldItalic.ttf"),
    // Subset from the web's copy (js/tools/bundle-iosevka.py), plus the
    // smaller "Iosevka Inline" for inline code.
    include_bytes!("../../../assets/fonts/Iosevka-Regular.ttf"),
    include_bytes!("../../../assets/fonts/Iosevka-Medium.ttf"),
    // Slanted copy (js/tools/slant-outfit.py) for italic code comments.
    include_bytes!("../../../assets/fonts/Iosevka-Italic.ttf"),
    include_bytes!("../../../assets/fonts/IosevkaInline-Regular.ttf"),
    include_bytes!("../../../assets/fonts/IosevkaInline-Medium.ttf"),
];

/// The asset source to pass to `Application::with_assets`.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(ICON_FILES
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| *bytes)
            .or_else(|| crate::file_icon::asset(path))
            .map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICON_FILES
            .iter()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| SharedString::from(*name))
            .chain(crate::file_icon::assets_with_prefix(path).map(SharedString::from))
            .collect())
    }
}

/// The text gamma GPUI's renderer applies when no `GPUI_FONTS_GAMMA` is set.
/// Its own default, 1.8, puts about 12% more ink on light-on-dark text than
/// Chromium draws for the same font and size; 1.0 matches it.
const FONT_GAMMA: &str = "1.0";

/// Sets the renderer's text gamma unless the user chose one. Call first in
/// `main`, before any thread starts: the renderer reads it once, at startup.
pub fn init_text_rendering_env() {
    if std::env::var_os("GPUI_FONTS_GAMMA").is_none() {
        // SAFETY: called at the top of `main`, while the process has a single
        // thread, so nothing reads the environment concurrently.
        unsafe { std::env::set_var("GPUI_FONTS_GAMMA", FONT_GAMMA) };
    }
}

/// Registers the bundled fonts and sets how
/// glyphs are antialiased.
///
/// Text is grayscale-antialiased, as the web app draws it: GPUI's default on
/// Linux is subpixel (LCD) antialiasing whenever the GPU can blend it, which
/// gives every glyph colour fringes and makes long text read heavier and
/// fuzzier than the same text in Chromium.
pub fn load_fonts(cx: &mut App) -> Result<()> {
    cx.text_system()
        .add_fonts(FONTS.iter().map(|bytes| Cow::Borrowed(*bytes)).collect())?;
    cx.set_text_rendering_mode(gpui::TextRenderingMode::Grayscale);
    Ok(())
}
