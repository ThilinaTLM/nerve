//! Typography, size and elevation tokens (docs/design-system.md §2). Every
//! size is in rem; only 1px borders, hairlines and handles use pixels.

use gpui::{App, BoxShadow, Div, Rems, Styled, div, point, px, rems};

use crate::theme::ActiveTheme;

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

/// Type roles (docs/design-system.md §2), the web's type scale
/// (`ui-kit/src/styles/theme.css` `--text-*`). A CSS px is a GPUI logical px
/// and both rems are 16px, so the values carry over unchanged. Sizes are in
/// rem, so the UI size setting (`window.set_rem_size`) scales all text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextRole {
    /// 13/18px glanceable extras: timestamps, counts, status bar.
    Caption,
    /// 13/20px for everything interactive or list-like.
    Ui,
    /// 15/23px prose the user reads (transcript, markdown; the web's
    /// markdown `line-height: 1.55`).
    Body,
    /// 16/24px dialog titles and empty states (medium weight).
    Heading,
    /// 13/19px monospace: code, commands, paths (with `.font_mono()`; the
    /// web's `pre` at `line-height: 1.45`).
    Code,
}

impl TextRole {
    pub const fn size(self) -> Rems {
        match self {
            TextRole::Caption | TextRole::Ui | TextRole::Code => rems(0.8125),
            TextRole::Body => rems(0.9375),
            TextRole::Heading => rems(1.),
        }
    }

    pub const fn line_height(self) -> Rems {
        match self {
            TextRole::Caption => rems(1.125),
            TextRole::Ui => rems(1.25),
            TextRole::Code => rems(1.1875),
            TextRole::Body => rems(1.4375),
            TextRole::Heading => rems(1.5),
        }
    }
}

/// The UI size: the rem in pixels. Every size token is in rem.
pub const DEFAULT_REM_SIZE: f32 = 16.;
pub const MIN_REM_SIZE: f32 = 10.;
pub const MAX_REM_SIZE: f32 = 24.;

/// Shell metrics.
pub const TITLE_BAR_HEIGHT: Rems = rems(1.875);
pub const TAB_BAR_HEIGHT: Rems = rems(1.75);
pub const STATUS_BAR_HEIGHT: Rems = rems(1.375);
pub const ROW_HEIGHT: Rems = rems(1.375);
/// Side inset of the transcript and composer, which use the pane's full width.
pub const CONTENT_INSET: Rems = rems(1.25);

/// Control heights.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ControlSize {
    /// 28px.
    Large,
    /// 24px, the default.
    #[default]
    Medium,
    /// 22px, also icon buttons.
    Small,
    /// 18px, dense chrome (status bar, tab close).
    Compact,
}

impl ControlSize {
    pub fn height(self) -> Rems {
        match self {
            ControlSize::Large => rems(1.75),
            ControlSize::Medium => rems(1.5),
            ControlSize::Small => rems(1.375),
            ControlSize::Compact => rems(1.125),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum IconSize {
    /// 16px.
    Large,
    /// 14px, the default.
    #[default]
    Medium,
    /// 13px, icon buttons and rows.
    Small,
    /// 11px.
    XSmall,
}

impl IconSize {
    pub fn rems(self) -> Rems {
        match self {
            IconSize::Large => rems(1.),
            IconSize::Medium => rems(0.875),
            IconSize::Small => rems(0.8125),
            IconSize::XSmall => rems(0.6875),
        }
    }
}

/// Radii.
pub mod radius {
    use gpui::{Rems, rems};
    pub const SM: Rems = rems(0.1875);
    pub const MD: Rems = rems(0.25);
    pub const LG: Rems = rems(0.375);
}

/// How far a layer floats. Only floating layers get a shadow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elevation {
    /// Menus, popovers, tooltips.
    Elevated,
    /// Palette, dialogs.
    Modal,
}

/// Styling helpers that apply design tokens to any element.
pub trait StyledExt: Styled + Sized {
    fn text_role(self, role: TextRole) -> Self {
        let el = self.text_size(role.size()).line_height(role.line_height());
        if role == TextRole::Code {
            el.font_mono()
        } else {
            el
        }
    }

    fn font_mono(self) -> Self {
        self.font_family(mono_font())
    }

    /// A horizontal flex row, items centred.
    fn h_flex(self) -> Self {
        self.flex().flex_row().items_center()
    }

    /// A vertical flex column.
    fn v_flex(self) -> Self {
        self.flex().flex_col()
    }

    /// A floating layer: elevated surface, border, radius and shadow.
    fn elevation(self, level: Elevation, cx: &App) -> Self {
        let c = &cx.theme().colors;
        let shadow = c.shadow;
        let layer = |y: f32, blur: f32| BoxShadow {
            color: shadow,
            offset: point(px(0.), px(y)),
            blur_radius: px(blur),
            spread_radius: px(0.),
            inset: false,
        };
        let shadows = match level {
            Elevation::Elevated => vec![layer(1., 2.), layer(3., 8.)],
            Elevation::Modal => vec![layer(1., 2.), layer(6., 16.), layer(12., 32.)],
        };
        self.bg(c.surface.elevated)
            .border_1()
            .border_color(c.border.default)
            .rounded(radius::LG)
            .shadow(shadows)
    }
}

impl<E: Styled> StyledExt for E {}

/// A horizontal flex row, items centred.
pub fn h_flex() -> Div {
    div().h_flex()
}

/// A vertical flex column.
pub fn v_flex() -> Div {
    div().v_flex()
}
