//! Typography and geometry tokens (ui-kit `theme.css`, docs/ui/styling.md).

use gpui::{Pixels, Styled, px};

/// Sans face for all UI text; bundled in `assets/fonts`.
pub const FONT_SANS: &str = "Outfit";
/// Monospace candidates for code, logs and paths, in order of preference.
/// Not bundled (too large); [`resolve_mono_font`] picks the first installed.
pub const MONO_FAMILIES: &[&str] = &[
    "Iosevka",
    "Iosevka Term",
    "IosevkaTerm Nerd Font",
    "JetBrains Mono",
    "DejaVu Sans Mono",
    "Menlo",
    "Consolas",
];

static MONO_FONT: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Picks the monospace family from the installed fonts. Call once at startup.
pub fn resolve_mono_font(cx: &gpui::App) {
    let installed = cx.text_system().all_font_names();
    let family = MONO_FAMILIES
        .iter()
        .find(|family| installed.iter().any(|name| name == *family))
        .map(|family| family.to_string())
        .unwrap_or_else(|| "monospace".to_string());
    let _ = MONO_FONT.set(family);
}

/// The resolved monospace family.
pub fn mono_font() -> &'static str {
    MONO_FONT
        .get()
        .map(String::as_str)
        .unwrap_or(MONO_FAMILIES[0])
}

/// The four type roles, 13–16px.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextRole {
    /// 13px glanceable extras: timestamps, counts, chips, captions.
    Caption,
    /// 13px for everything interactive or list-like.
    Ui,
    /// 15px prose the user reads (transcript, markdown).
    Body,
    /// 16px page, dialog and card titles (always medium weight).
    Title,
}

impl TextRole {
    pub fn size(self) -> Pixels {
        match self {
            TextRole::Caption | TextRole::Ui => px(13.),
            TextRole::Body => px(15.),
            TextRole::Title => px(16.),
        }
    }

    pub fn line_height(self) -> Pixels {
        match self {
            TextRole::Caption => px(18.),
            TextRole::Ui => px(20.),
            TextRole::Body => px(22.),
            TextRole::Title => px(24.),
        }
    }
}

/// Control heights: default and small.
pub const CONTROL_HEIGHT: Pixels = px(28.);
pub const CONTROL_HEIGHT_SM: Pixels = px(24.);
/// The one icon-action size.
pub const ICON_ACTION_SIZE: Pixels = px(24.);

/// Radii derived from the 6px base radius.
pub mod radius {
    use gpui::{Pixels, px};
    pub const SM: Pixels = px(3.);
    pub const MD: Pixels = px(4.);
    pub const LG: Pixels = px(6.);
    pub const XL: Pixels = px(8.);
    pub const XXL: Pixels = px(10.);
}

/// Styling helpers that apply design tokens to any element.
pub trait StyledExt: Styled + Sized {
    fn text_role(self, role: TextRole) -> Self {
        self.text_size(role.size()).line_height(role.line_height())
    }

    fn font_mono(self) -> Self {
        self.font_family(mono_font())
    }
}

impl<E: Styled> StyledExt for E {}
