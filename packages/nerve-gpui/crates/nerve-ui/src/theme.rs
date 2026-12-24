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
    /// Field outlines (`--input`).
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

/// One status tone's colours.
#[derive(Clone, Copy, Debug)]
pub struct StatusColors {
    /// Readable text and icon colour.
    pub fg: Hsla,
    /// 10% tint for callouts and tinted controls.
    pub background: Hsla,
    /// 40% edge for callouts and pending outlines.
    pub border: Hsla,
}

/// Surfaces, from the chrome (title bar, docks, tab bars, status bar) up to
/// floating layers. The editor surface (panes, transcript) is the brightest
/// flat surface; only `elevated` layers get a shadow.
#[derive(Clone, Copy, Debug)]
pub struct SurfaceColors {
    pub chrome: Hsla,
    pub editor: Hsla,
    /// A raised card on the editor surface (the composer), between the
    /// editor and `elevated`.
    pub card: Hsla,
    pub elevated: Hsla,
    /// Inset for code, tool output and fields on the editor surface.
    pub well: Hsla,
    /// The same inset on the chrome.
    pub well_chrome: Hsla,
    /// Text fields, segmented tracks, and code in dialogs: a faint tint that
    /// sets them off from whatever surface they are on.
    pub field: Hsla,
    /// The track under tab strips (dock rails and the centre tabs), half a
    /// well step below the chrome, so the active tab reads as the surface
    /// under it filling the track.
    pub chrome_track: Hsla,
}

/// Interaction states of a control. `element` is filled at rest; `ghost` is
/// transparent until hovered (rows, icon buttons, tabs).
#[derive(Clone, Copy, Debug)]
pub struct ElementColors {
    pub background: Hsla,
    pub hover: Hsla,
    pub active: Hsla,
    pub selected: Hsla,
    pub disabled: Hsla,
}

#[derive(Clone, Copy, Debug)]
pub struct BorderColors {
    /// Region edges and outlines.
    pub default: Hsla,
    /// Dividers inside a surface.
    pub variant: Hsla,
    /// Focus ring.
    pub focused: Hsla,
    /// Selected outlined control.
    pub selected: Hsla,
    /// Text field outlines.
    pub input: Hsla,
}

/// Foreground levels; used for both text and icons.
#[derive(Clone, Copy, Debug)]
pub struct TextColors {
    pub default: Hsla,
    /// Resting tree and list rows: a step below `default`, which selected
    /// rows switch to.
    pub row: Hsla,
    pub muted: Hsla,
    pub placeholder: Hsla,
    pub disabled: Hsla,
    pub accent: Hsla,
}

/// Solid fills for the one primary or destructive action in a view.
#[derive(Clone, Copy, Debug)]
pub struct SolidColors {
    pub accent: Hsla,
    pub on_accent: Hsla,
    pub destructive: Hsla,
    pub on_destructive: Hsla,
}

/// Code token colours, mirroring `--syntax-*` in `theme.css` (and
/// `ui-kit/src/lib/highlighting/syntax-theme.ts`, which maps scopes onto these
/// roles). Plain text sits a step below the prose foreground; diff and link
/// roles reuse the status palette.
#[derive(Clone, Copy, Debug)]
pub struct SyntaxColors {
    pub plain: Hsla,
    pub variable: Hsla,
    pub punctuation: Hsla,
    pub comment: Hsla,
    pub keyword: Hsla,
    pub string: Hsla,
    pub number: Hsla,
    pub function: Hsla,
    pub r#type: Hsla,
    pub property: Hsla,
    pub added: Hsla,
    pub removed: Hsla,
    pub changed: Hsla,
    pub link: Hsla,
}

/// Code token colours are toned down from the web's `--syntax-*` chroma, so
/// tool output and code blocks read quieter than the prose around them.
const SYNTAX_CHROMA: f32 = 0.7;

/// The per-theme `--syntax-*` inputs: variable, punctuation, comment, keyword,
/// string, number, function, type, property.
fn syntax_inputs(id: ThemeId) -> [Oklch; 9] {
    match id {
        ThemeId::NerveLight => [
            oklch(0.4, 0.03, 96.0),
            oklch(0.51, 0.02, 96.0),
            oklch(0.51, 0.032, 110.0),
            oklch(0.49, 0.15, 25.0),
            oklch(0.47, 0.11, 150.0),
            oklch(0.48, 0.14, 310.0),
            oklch(0.48, 0.14, 265.0),
            oklch(0.47, 0.09, 210.0),
            oklch(0.49, 0.13, 78.0),
        ],
        ThemeId::NerveDark => [
            oklch(0.88, 0.015, 95.0),
            oklch(0.7, 0.02, 95.0),
            oklch(0.66, 0.03, 110.0),
            oklch(0.76, 0.13, 32.0),
            oklch(0.78, 0.13, 150.0),
            oklch(0.79, 0.12, 315.0),
            oklch(0.78, 0.12, 265.0),
            oklch(0.8, 0.09, 210.0),
            oklch(0.82, 0.11, 85.0),
        ],
        ThemeId::Graphite => [
            oklch(0.89, 0.008, 78.0),
            oklch(0.72, 0.01, 75.0),
            oklch(0.68, 0.02, 100.0),
            oklch(0.76, 0.117, 32.0),
            oklch(0.78, 0.117, 150.0),
            oklch(0.79, 0.108, 315.0),
            oklch(0.78, 0.108, 265.0),
            oklch(0.8, 0.081, 210.0),
            oklch(0.82, 0.1, 85.0),
        ],
        ThemeId::MelangeLight => [
            oklch(0.42, 0.028, 49.4),
            oklch(0.5, 0.03, 60.0),
            oklch(0.5, 0.02, 50.0),
            oklch(0.51, 0.15, 48.0),
            oklch(0.489, 0.121, 270.1),
            oklch(0.507, 0.205, 24.2),
            oklch(0.47, 0.1, 85.0),
            oklch(0.478, 0.07, 210.0),
            oklch(0.475, 0.1, 150.0),
        ],
        ThemeId::MelangeDark => [
            oklch(0.89, 0.018, 64.9),
            oklch(0.67, 0.03, 70.0),
            oklch(0.7, 0.03, 65.9),
            oklch(0.749, 0.117, 59.9),
            oklch(0.743, 0.054, 277.8),
            oklch(0.68, 0.13, 28.0),
            oklch(0.829, 0.113, 82.5),
            oklch(0.8, 0.075, 205.0),
            oklch(0.75, 0.09, 150.0),
        ],
        ThemeId::Indigo => [
            oklch(0.93, 0.026, 251.7),
            oklch(0.78, 0.035, 285.0),
            oklch(0.75, 0.16, 304.7),
            oklch(0.86, 0.135, 68.0),
            oklch(0.918, 0.169, 139.8),
            oklch(0.83, 0.125, 7.0),
            oklch(0.868, 0.178, 94.1),
            oklch(0.94, 0.092, 195.7),
            oklch(0.81, 0.18, 325.7),
        ],
    }
}

/// The semantic colour tokens views use (docs/design-system.md §2). Never
/// pass raw colours to views; add a token here instead.
#[derive(Clone, Debug)]
pub struct Colors {
    pub surface: SurfaceColors,
    pub element: ElementColors,
    pub ghost: ElementColors,
    pub border: BorderColors,
    pub text: TextColors,
    pub solid: SolidColors,

    pub syntax: SyntaxColors,

    pub text_selection: Hsla,
    pub scrollbar_thumb: Hsla,
    pub scrollbar_thumb_hover: Hsla,
    pub drop_target: Hsla,
    pub scrim: Hsla,
    pub shadow: Hsla,

    pub brand: StatusColors,
    pub info: StatusColors,
    pub success: StatusColors,
    pub warning: StatusColors,
    pub destructive: StatusColors,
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
        let chrome = bg.lighten(i.steps.panel);
        let element = fg.mix(i.mixes.muted, bg);
        let border = fg.mix(i.mixes.border, bg);
        // Text on the accent fill. A light accent takes deep ink in its own
        // hue (neutral black looks like a stain on it); a dark one takes white.
        let on_solid = if i.primary.l > 0.62 {
            oklch(0.22, 0.04, i.primary.h)
        } else {
            oklch(0.99, 0.002, 70.0)
        };
        let status = |c: Oklch| StatusColors {
            fg: c.into(),
            background: c.alpha(0.10).into(),
            border: c.alpha(0.40).into(),
        };
        let muted_foreground = fg.mix(i.mixes.muted_foreground, bg);
        let [
            variable,
            punctuation,
            comment,
            keyword,
            string,
            number,
            function,
            r#type,
            property,
        ] = syntax_inputs(id).map(|c| {
            Hsla::from(Oklch {
                c: c.c * SYNTAX_CHROMA,
                ..c
            })
        });
        let syntax = SyntaxColors {
            plain: fg.mix(0.5, muted_foreground).into(),
            variable,
            punctuation,
            comment,
            keyword,
            string,
            number,
            function,
            r#type,
            property,
            added: i.success.into(),
            removed: i.destructive.into(),
            changed: i.warning.into(),
            link: i.info.into(),
        };
        let shadow = if dark {
            gpui::hsla(35.0 / 360.0, 0.30, 0.04, 0.35)
        } else {
            gpui::hsla(35.0 / 360.0, 0.25, 0.25, 0.18)
        };

        let colors = Colors {
            surface: SurfaceColors {
                chrome: chrome.into(),
                editor: bg.into(),
                card: bg.lighten(i.steps.card).into(),
                elevated: bg.lighten(i.steps.popover).into(),
                well: bg.lighten(i.steps.well).into(),
                well_chrome: chrome.lighten(i.steps.well).into(),
                field: fg.mix(i.mixes.input, bg).alpha(0.3).into(),
                chrome_track: chrome.lighten(i.steps.well * 0.5).into(),
            },
            element: ElementColors {
                background: element.into(),
                hover: fg.mix(i.mixes.muted + 0.04, bg).into(),
                active: fg.mix(i.mixes.muted + 0.08, bg).into(),
                selected: i.primary.alpha(0.14).into(),
                disabled: element.alpha(0.5).into(),
            },
            ghost: ElementColors {
                background: transparent.into(),
                hover: fg.alpha(0.045).into(),
                active: fg.alpha(0.08).into(),
                selected: i.primary.alpha(0.12).into(),
                disabled: transparent.into(),
            },
            border: BorderColors {
                default: border.into(),
                variant: border.alpha(0.6).into(),
                focused: i.primary.alpha(0.5).into(),
                selected: i.primary.alpha(0.4).into(),
                input: fg.mix(i.mixes.input, bg).into(),
            },
            text: TextColors {
                default: fg.into(),
                row: fg.mix((1. + i.mixes.muted_foreground) / 2., bg).into(),
                muted: fg.mix(i.mixes.muted_foreground, bg).into(),
                placeholder: fg.mix(0.55, bg).into(),
                disabled: fg.mix(0.40, bg).into(),
                accent: i.primary.into(),
            },
            solid: SolidColors {
                accent: i.primary.into(),
                on_accent: on_solid.into(),
                destructive: i.destructive_solid.into(),
                on_destructive: oklch(1.0, 0.0, 0.0).into(),
            },

            syntax,

            text_selection: i.primary.alpha(0.22).into(),
            scrollbar_thumb: fg.alpha(0.20).into(),
            scrollbar_thumb_hover: fg.alpha(0.32).into(),
            drop_target: i.primary.alpha(0.12).into(),
            scrim: bg.alpha(0.6).into(),
            shadow,

            brand: status(i.primary),
            info: status(i.info),
            success: status(i.success),
            warning: status(i.warning),
            destructive: status(i.destructive),
        };
        Theme { id, colors }
    }

    pub fn status(&self, tone: Tone) -> StatusColors {
        let c = &self.colors;
        match tone {
            Tone::Neutral => StatusColors {
                fg: c.text.muted,
                background: c.element.background,
                border: c.border.default,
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
