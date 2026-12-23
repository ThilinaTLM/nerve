//! `StatusGlyph.svelte`: which states spin and which icon a still glyph uses.

use super::*;

#[test]
fn info_spins_unless_a_named_glyph_or_a_wait_overrides_it() {
    assert!(GlyphSpec::new(Tone::Info).spins());
    assert!(!GlyphSpec::new(Tone::Info).waiting(true).spins());
    assert!(
        !GlyphSpec::new(Tone::Info)
            .glyph(Some(CardGlyph::Pending))
            .spins()
    );
    assert!(
        GlyphSpec::new(Tone::Info)
            .glyph(Some(CardGlyph::Pending))
            .pulse(true)
            .spins()
    );
    // A waiting card pulses on the web, but a wait never spins.
    assert!(
        !GlyphSpec::new(Tone::Warning)
            .pulse(true)
            .waiting(true)
            .spins()
    );
}

#[test]
fn settled_tones_map_to_circled_icons() {
    let icon = |tone| GlyphSpec::new(tone).icon();
    assert_eq!(icon(Tone::Success), IconName::CircleCheck);
    assert_eq!(icon(Tone::Destructive), IconName::CircleX);
    assert_eq!(icon(Tone::Warning), IconName::CircleAlert);
    assert_eq!(icon(Tone::Neutral), IconName::Circle);
    assert_eq!(
        GlyphSpec::new(Tone::Warning).waiting(true).icon(),
        IconName::CircleQuestionMark
    );
    assert_eq!(
        GlyphSpec::new(Tone::Info)
            .glyph(Some(CardGlyph::Pending))
            .icon(),
        IconName::ClockFading
    );
}
