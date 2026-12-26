//! Typography, size and elevation tokens (docs/ui/design-system.md §2). Every
//! size is in rem; only 1px borders, hairlines and handles use pixels.

use gpui::{App, BoxShadow, Div, Rems, Styled, div, point, px, rems};

use crate::theme::ActiveTheme;

/// Sans face for all UI text; bundled in `assets/fonts`.
pub const FONT_SANS: &str = "Outfit";
/// Monospace face for code, logs and paths; bundled in `assets/fonts`.
pub const FONT_MONO: &str = "Iosevka";
/// Iosevka drawn at 0.9 of the font size (`js/tools/bundle-iosevka.py`), for
/// inline code in prose: GPUI shapes a line at one size, and the web sets
/// inline `code` at `0.9em`.
pub const FONT_MONO_INLINE: &str = "Iosevka Inline";

/// Type roles (docs/ui/design-system.md §2), the web's type scale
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
    /// 12/18px monospace: code, commands, paths (with `.font_mono()`), a
    /// step below the web's 13px `pre` so code reads quieter than prose.
    Code,
}

impl TextRole {
    pub const fn size(self) -> Rems {
        match self {
            TextRole::Caption | TextRole::Ui => rems(0.8125),
            TextRole::Code => rems(0.78125),
            TextRole::Body => rems(0.9375),
            TextRole::Heading => rems(1.),
        }
    }

    pub const fn line_height(self) -> Rems {
        match self {
            TextRole::Caption => rems(1.125),
            TextRole::Ui => rems(1.25),
            TextRole::Code => rems(1.0625),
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
pub const TITLE_BAR_HEIGHT: Rems = rems(2.5);
pub const TAB_BAR_HEIGHT: Rems = rems(2.);
pub const STATUS_BAR_HEIGHT: Rems = rems(1.375);
pub const ROW_HEIGHT: Rems = rems(1.25);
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
        if crate::phone::touch_sizes() {
            return match self {
                ControlSize::Large => rems(2.5),
                ControlSize::Medium => rems(2.25),
                ControlSize::Small => rems(2.),
                ControlSize::Compact => rems(1.625),
            };
        }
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
        self.font_family(FONT_MONO)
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
