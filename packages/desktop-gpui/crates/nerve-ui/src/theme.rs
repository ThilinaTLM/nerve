//! Theme tokens. A theme is only colour inputs (background, foreground, primary,
//! the status colours); every other token is derived once here with the same
//! steps and mixes as `packages/ui-kit/src/styles/theme.css`. Keep both in sync.

use gpui::{App, Global, Hsla};

use crate::color::{Oklch, oklch};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThemeId {
    NerveLight,
    NerveDark,
    MelangeLight,
    MelangeDark,
    Graphite,
    Indigo,
}

impl ThemeId {
    pub const ALL: [ThemeId; 6] = [
        ThemeId::NerveLight,
        ThemeId::NerveDark,
        ThemeId::MelangeLight,
        ThemeId::MelangeDark,
        ThemeId::Graphite,
        ThemeId::Indigo,
    ];

    /// The id `contracts/settings` uses (`colorThemeSchema`).
    pub fn key(self) -> &'static str {
        match self {
            ThemeId::NerveLight => "nerve-light",
            ThemeId::NerveDark => "nerve-dark",
            ThemeId::MelangeLight => "melange-light",
            ThemeId::MelangeDark => "melange-dark",
            ThemeId::Graphite => "graphite",
            ThemeId::Indigo => "indigo",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|id| id.key() == key)
    }

    pub fn is_dark(self) -> bool {
        !matches!(self, ThemeId::NerveLight | ThemeId::MelangeLight)
    }
}

/// The per-theme inputs, mirroring one `[data-theme=…]` block.
#[derive(Clone, Copy, Debug)]
struct ThemeInputs {
    background: Oklch,
    foreground: Oklch,
    primary: Oklch,
    success: Oklch,
    warning: Oklch,
    info: Oklch,
    destructive: Oklch,
    destructive_solid: Oklch,
    steps: Steps,
    mixes: Mixes,
}

/// Lightness offsets of the surface ladder from the background.
#[derive(Clone, Copy, Debug)]
struct Steps {
    card: f32,
    popover: f32,
    panel: f32,
    well: f32,
}

/// Share of foreground mixed into the background.
#[derive(Clone, Copy, Debug)]
struct Mixes {
    muted: f32,
    border: f32,
    input: f32,
    muted_foreground: f32,
}

const LIGHT_STEPS: Steps = Steps {
    card: 0.02,
    popover: 0.03,
    panel: -0.025,
    well: -0.03,
};
const DARK_STEPS: Steps = Steps {
    card: 0.03,
    popover: 0.05,
    panel: -0.03,
    well: -0.03,
};
const LIGHT_MIXES: Mixes = Mixes {
    muted: 0.09,
    border: 0.17,
    input: 0.36,
    muted_foreground: 0.77,
};
const DARK_MIXES: Mixes = Mixes {
    muted: 0.10,
    border: 0.19,
    input: 0.28,
    muted_foreground: 0.75,
};

fn inputs(id: ThemeId) -> ThemeInputs {
    match id {
        ThemeId::NerveLight => ThemeInputs {
            background: oklch(0.965, 0.012, 92.0),
            foreground: oklch(0.3438, 0.0269, 95.7),
            primary: oklch(0.57, 0.1375, 39.0),
            success: oklch(0.47, 0.17, 149.2),
            warning: oklch(0.5, 0.16, 70.1),
            info: oklch(0.49, 0.158, 254.1),
            destructive: oklch(0.5, 0.19, 27.0),
            destructive_solid: oklch(0.55, 0.21, 27.5),
            steps: LIGHT_STEPS,
            mixes: LIGHT_MIXES,
        },
        ThemeId::NerveDark => ThemeInputs {
            background: oklch(0.264, 0.018, 80.0),
            foreground: oklch(0.9, 0.012, 95.0),
            primary: oklch(0.6724, 0.1308, 38.8),
            success: oklch(0.78, 0.176, 149.2),
            warning: oklch(0.828, 0.16, 70.1),
            info: oklch(0.8, 0.134, 254.1),
            destructive: oklch(0.8, 0.114, 25.5),
            destructive_solid: oklch(0.58, 0.21, 27.5),
            steps: DARK_STEPS,
            mixes: Mixes {
                muted_foreground: 0.83,
                ..DARK_MIXES
            },
        },
        ThemeId::MelangeLight => ThemeInputs {
            background: oklch(0.958, 0.006, 70.0),
            foreground: oklch(0.398, 0.028, 49.4),
            primary: oklch(0.55, 0.145, 52.6),
            success: oklch(0.475, 0.071, 154.2),
            warning: oklch(0.49, 0.11, 76.5),
            info: oklch(0.489, 0.121, 270.1),
            destructive: oklch(0.507, 0.205, 24.2),
            destructive_solid: oklch(0.55, 0.2, 24.2),
            steps: LIGHT_STEPS,
            mixes: Mixes {
                muted: 0.11,
                border: 0.25,
                input: 0.46,
                muted_foreground: 0.89,
            },
        },
        ThemeId::MelangeDark => ThemeInputs {
            background: oklch(0.268, 0.008, 59.3),
            foreground: oklch(0.916, 0.018, 64.9),
            primary: oklch(0.749, 0.117, 59.9),
            success: oklch(0.77, 0.075, 154.9),
            warning: oklch(0.829, 0.113, 82.5),
            info: oklch(0.785, 0.055, 277.8),
            destructive: oklch(0.8, 0.105, 31.4),
            destructive_solid: oklch(0.55, 0.15, 25.0),
            steps: Steps {
                card: 0.025,
                popover: 0.044,
                ..DARK_STEPS
            },
            mixes: Mixes {
                border: 0.23,
                input: 0.33,
                muted_foreground: 0.88,
                ..DARK_MIXES
            },
        },
        ThemeId::Graphite => ThemeInputs {
            background: oklch(0.22, 0.006, 65.0),
            foreground: oklch(0.91, 0.006, 80.0),
            primary: oklch(0.7, 0.15, 40.0),
            success: oklch(0.78, 0.15, 150.0),
            warning: oklch(0.82, 0.14, 75.0),
            info: oklch(0.78, 0.12, 250.0),
            destructive: oklch(0.76, 0.13, 25.0),
            destructive_solid: oklch(0.58, 0.2, 27.0),
            steps: DARK_STEPS,
            mixes: Mixes {
                muted_foreground: 0.82,
                ..DARK_MIXES
            },
        },
        ThemeId::Indigo => ThemeInputs {
            background: oklch(0.28, 0.05, 283.5),
            foreground: oklch(0.946, 0.026, 251.7),
            primary: oklch(0.868, 0.178, 94.1),
            success: oklch(0.918, 0.169, 139.8),
            warning: oklch(0.86, 0.135, 68.0),
            info: oklch(0.94, 0.092, 195.7),
            destructive: oklch(0.83, 0.125, 7.0),
            destructive_solid: oklch(0.55, 0.2, 26.8),
            steps: DARK_STEPS,
            mixes: Mixes {
                muted_foreground: 0.90,
                ..DARK_MIXES
            },
        },
    }
}

/// A tone from the shared status vocabulary (`StatusTone` in ui-kit).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Tone {
    #[default]
    Neutral,
    Brand,
    Info,
    Success,
    Warning,
    Destructive,
}

/// One tone's colours: readable text/icon colour, 8% tint and 40% edge.
#[derive(Clone, Copy, Debug)]
pub struct ToneColors {
    pub base: Hsla,
    pub subtle: Hsla,
    pub strong: Hsla,
}

#[derive(Clone, Debug)]
pub struct Colors {
    // Surfaces, deepest to highest, plus the inset.
    pub panel: Hsla,
    pub background: Hsla,
    pub card: Hsla,
    pub popover: Hsla,
    pub well: Hsla,
    pub well_on_panel: Hsla,
    pub well_on_card: Hsla,
    pub chrome_track: Hsla,

    pub foreground: Hsla,
    pub muted_foreground: Hsla,
    pub muted: Hsla,
    pub border: Hsla,
    pub border_subtle: Hsla,
    pub input: Hsla,
    pub input_background: Hsla,

    pub primary: Hsla,
    pub primary_foreground: Hsla,
    pub destructive_solid: Hsla,
    pub destructive_solid_foreground: Hsla,

    pub hover: Hsla,
    pub selected: Hsla,
    pub focus: Hsla,
    pub text_selection: Hsla,
    pub scrim: Hsla,
    pub shadow: Hsla,
    pub overlay_highlight: Hsla,

    pub brand: ToneColors,
    pub info: ToneColors,
    pub success: ToneColors,
    pub warning: ToneColors,
    pub destructive: ToneColors,
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub id: ThemeId,
    pub colors: Colors,
}

impl Global for Theme {}

impl Theme {
    pub fn new(id: ThemeId) -> Self {
        let i = inputs(id);
        let dark = id.is_dark();
        let transparent = Oklch {
            l: 0.0,
            c: 0.0,
            h: 0.0,
            alpha: 0.0,
        };
        let bg = i.background;
        let fg = i.foreground;
        let card = bg.lighten(i.steps.card);
        let popover = bg.lighten(i.steps.popover);
        let panel = bg.lighten(i.steps.panel);
        let border = fg.mix(i.mixes.border, bg);
        let input = fg.mix(i.mixes.input, bg);
        let on_solid = if dark {
            oklch(0.17, 0.008, 60.0)
        } else {
            oklch(0.99, 0.002, 70.0)
        };
        let tone = |c: Oklch| ToneColors {
            base: c.into(),
            subtle: c.alpha(0.08).into(),
            strong: c.alpha(0.40).into(),
        };
        let shadow = if dark {
            gpui::hsla(35.0 / 360.0, 0.30, 0.04, 0.22)
        } else {
            gpui::hsla(35.0 / 360.0, 0.25, 0.25, 0.22)
        };

        let colors = Colors {
            panel: panel.into(),
            background: bg.into(),
            card: card.into(),
            popover: popover.into(),
            well: bg.lighten(i.steps.well).into(),
            well_on_panel: panel.lighten(i.steps.well).into(),
            well_on_card: card.lighten(i.steps.well).into(),
            chrome_track: panel.lighten(i.steps.well * 0.5).into(),

            foreground: fg.into(),
            muted_foreground: fg.mix(i.mixes.muted_foreground, bg).into(),
            muted: fg.mix(i.mixes.muted, bg).into(),
            border: border.into(),
            border_subtle: border.alpha(0.6).into(),
            input: input.into(),
            input_background: if dark { input.alpha(0.3) } else { transparent }.into(),

            primary: i.primary.into(),
            primary_foreground: on_solid.into(),
            destructive_solid: i.destructive_solid.into(),
            destructive_solid_foreground: oklch(1.0, 0.0, 0.0).into(),

            hover: fg.alpha(0.045).into(),
            selected: i.primary.alpha(0.12).into(),
            focus: i.primary.alpha(0.5).into(),
            text_selection: i.primary.alpha(0.22).into(),
            scrim: bg.alpha(0.6).into(),
            shadow,
            overlay_highlight: if dark { fg.alpha(0.07) } else { transparent }.into(),

            brand: tone(i.primary),
            info: tone(i.info),
            success: tone(i.success),
            warning: tone(i.warning),
            destructive: tone(i.destructive),
        };
        Theme { id, colors }
    }

    pub fn tone(&self, tone: Tone) -> ToneColors {
        let c = &self.colors;
        match tone {
            Tone::Neutral => ToneColors {
                base: c.muted_foreground,
                subtle: c.muted,
                strong: c.border,
            },
            Tone::Brand => c.brand,
            Tone::Info => c.info,
            Tone::Success => c.success,
            Tone::Warning => c.warning,
            Tone::Destructive => c.destructive,
        }
    }
}

/// Access the active theme from any context.
pub trait ActiveTheme {
    fn theme(&self) -> &Theme;
}

impl ActiveTheme for App {
    fn theme(&self) -> &Theme {
        self.global::<Theme>()
    }
}

pub fn set_theme(id: ThemeId, cx: &mut App) {
    cx.set_global(Theme::new(id));
    cx.refresh_windows();
}
