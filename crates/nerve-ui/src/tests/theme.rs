//! The readability rules every built-in theme meets. They come from the web's
//! `theme-contrast.test.ts` and `themeRuleProblemsOf`.

use gpui::{Hsla, Rgba};

use super::*;
use crate::color::Oklch;

const MINIMUM_TEXT: f32 = 4.5;
/// Status labels and dots are non-text marks.
const MINIMUM_STATUS: f32 = 3.0;
const SUBTLE_ALPHA: f32 = 0.08;
const SELECTED_ALPHA: f32 = 0.12;
const MINIMUM_PRIMARY_CHROMA: f32 = 0.09;
const MINIMUM_ROLE_DISTANCE: f32 = 0.08;
const MAXIMUM_QUIET_CHROMA: f32 = 0.04;

type Linear = [f32; 3];

fn linear(color: Hsla) -> Linear {
    let rgba = Rgba::from(color);
    [rgba.r, rgba.g, rgba.b].map(|v| {
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    })
}

fn over(top: Linear, under: Linear, alpha: f32) -> Linear {
    std::array::from_fn(|i| top[i] * alpha + under[i] * (1. - alpha))
}

fn luminance([r, g, b]: Linear) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn contrast(a: Linear, b: Linear) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn distance(a: Oklch, b: Oklch) -> f32 {
    let lab = |c: Oklch| {
        let h = c.h.to_radians();
        [c.l, c.c * h.cos(), c.c * h.sin()]
    };
    let (a, b) = (lab(a), lab(b));
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
}

#[track_caller]
fn readable(id: ThemeId, what: &str, text: Linear, surface: Linear, minimum: f32) {
    let ratio = contrast(text, surface);
    assert!(
        ratio >= minimum,
        "{}: {what} has contrast {ratio:.2}:1, below {minimum}:1",
        id.key()
    );
}

/// The surfaces text sits on.
fn surfaces(colors: &Colors) -> [(&'static str, Linear); 5] {
    let s = &colors.surface;
    [
        ("background", linear(s.editor)),
        ("card", linear(s.card)),
        ("popover", linear(s.elevated)),
        ("panel", linear(s.chrome)),
        ("well", linear(s.well)),
    ]
}

#[test]
fn status_tones_are_readable_on_their_tints_and_the_selected_tint() {
    for id in ThemeId::ALL {
        let c = Theme::new(id).colors;
        let tones = [c.success.fg, c.warning.fg, c.info.fg, c.destructive.fg];
        for (name, surface) in surfaces(&c) {
            for tone in tones {
                let tone = linear(tone);
                let subtle = over(tone, surface, SUBTLE_ALPHA);
                readable(id, name, tone, subtle, MINIMUM_TEXT);
                let selected = over(linear(c.solid.accent), surface, SELECTED_ALPHA);
                readable(id, name, tone, selected, MINIMUM_STATUS);
            }
            let selected = over(linear(c.solid.accent), surface, SELECTED_ALPHA);
            for text in [c.text.default, c.text.muted] {
                readable(id, name, linear(text), selected, MINIMUM_TEXT);
            }
        }
    }
}

#[test]
fn code_is_readable_on_the_surfaces_code_blocks_sit_on() {
    for id in ThemeId::ALL {
        let c = Theme::new(id).colors;
        let s = c.syntax;
        let roles = [
            s.plain,
            s.variable,
            s.punctuation,
            s.comment,
            s.keyword,
            s.string,
            s.number,
            s.function,
            s.r#type,
            s.property,
            s.added,
            s.removed,
            s.changed,
            s.link,
        ];
        for surface in [c.surface.well, c.surface.card, c.surface.editor] {
            for role in roles {
                readable(id, "syntax", linear(role), linear(surface), MINIMUM_TEXT);
            }
        }
    }
}

#[test]
fn surfaces_stay_subdued_and_the_accent_identifiable() {
    for id in ThemeId::ALL {
        let i = inputs(id);
        let dark = id.is_dark();
        let limit = if dark { 0.05 } else { 0.03 };
        assert!(i.background.c <= limit, "{}: background chroma", id.key());
        assert!(
            i.primary.c >= MINIMUM_PRIMARY_CHROMA,
            "{}: primary chroma",
            id.key()
        );
        assert_eq!(
            i.background.l < i.foreground.l,
            dark,
            "{}: inverted surface",
            id.key()
        );
    }
}

#[test]
fn syntax_roles_differ_and_frequent_ones_stay_quiet() {
    for id in ThemeId::ALL {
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
        ] = syntax_inputs(id);
        let roles = [keyword, string, number, function, r#type, property, comment];
        for (i, a) in roles.iter().enumerate() {
            for b in &roles[i + 1..] {
                assert!(
                    distance(*a, *b) >= MINIMUM_ROLE_DISTANCE,
                    "{}: two syntax roles look alike",
                    id.key()
                );
            }
        }
        for quiet in [variable, punctuation] {
            assert!(quiet.c <= MAXIMUM_QUIET_CHROMA, "{}: loud syntax", id.key());
        }
    }
}

#[test]
fn graphite_has_its_own_status_palette() {
    let (graphite, dark) = (inputs(ThemeId::Graphite), inputs(ThemeId::NerveDark));
    assert_ne!(graphite.success, dark.success);
    assert_ne!(graphite.warning, dark.warning);
    assert_ne!(graphite.info, dark.info);
    assert_ne!(graphite.destructive, dark.destructive);
}
