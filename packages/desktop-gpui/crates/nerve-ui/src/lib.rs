//! Nerve's design system for GPUI. Tokens mirror `packages/ui-kit` so the
//! native client and the web app look the same; see docs/ui/styling.md.

/// A keystroke with the platform's primary modifier: `cmd-` on macOS, `ctrl-`
/// elsewhere. (GPUI 0.3.0 does not parse `secondary-` yet.)
#[macro_export]
macro_rules! secondary {
    ($keys:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $keys)
        } else {
            concat!("ctrl-", $keys)
        }
    };
}

pub mod assets;
pub mod color;
pub mod components;
pub mod icon;
pub mod style;
pub mod text_area;
pub mod theme;

pub use assets::{Assets, load_fonts};
pub use icon::{Icon, IconName, Spinner};
pub use style::{StyledExt, TextRole};
pub use theme::{ActiveTheme, Theme, ThemeId, Tone, set_theme};
