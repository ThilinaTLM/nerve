//! Nerve's design system for GPUI: semantic tokens derived from the ui-kit
//! themes, primitives and components. See docs/ui/design-system.md.

/// A keystroke with the platform's primary modifier: `cmd-` on macOS, `ctrl-`
/// elsewhere. (GPUI 0.3.0 does not parse `secondary-` yet.)
#[macro_export]
macro_rules! secondary {
    ($keys:literal) => {
        if $crate::platform::Platform::current().is_mac() {
            concat!("cmd-", $keys)
        } else {
            concat!("ctrl-", $keys)
        }
    };
}

pub mod assets;
pub mod code_editor;
pub mod color;
pub mod components;
pub mod file_icon;
mod file_icon_data;
pub mod focus;
pub mod icon;
pub mod label;
pub mod media;
pub mod motion;
pub mod perf;
pub mod phone;
pub mod platform;
pub mod press;
pub mod provider_icon;
pub mod search;
pub mod selection;
pub mod smooth_scroll;
pub mod style;
pub mod text_area;
pub mod text_atoms;
pub mod text_units;
pub mod theme;
pub mod touch;
pub mod window_frame;

pub use assets::{Assets, init_text_rendering_env, load_fonts};
pub use file_icon::{FileIcon, file_icon};
pub use icon::{Icon, IconName, Spinner};
pub use label::{Label, TextColor};
pub use provider_icon::provider_icon;
pub use style::{ControlSize, Elevation, IconSize, StyledExt, TextRole, h_flex, v_flex};
pub use text_area::{NavKey, TextArea, TextAreaEvent};
pub use text_atoms::{Atom, AtomRecognizer, LiveLabel};
pub use theme::{ActiveTheme, Theme, ThemeId, Tone, set_theme};
pub use touch::MenuGesture;

/// Everything a view usually needs.
pub mod prelude {
    pub use crate::components::*;
    pub use crate::{
        ActiveTheme, ControlSize, Elevation, Icon, IconName, IconSize, Label, MenuGesture, NavKey,
        Spinner, StyledExt, TextArea, TextAreaEvent, TextColor, TextRole, Tone, h_flex,
        provider_icon, v_flex,
    };
}

/// Pins the GPUI caching behaviour the app's view structure relies on.
#[cfg(test)]
#[path = "tests/gpui_caching.rs"]
mod gpui_caching;
