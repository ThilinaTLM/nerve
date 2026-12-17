use super::*;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.004
}

#[test]
fn converts_white_and_black() {
    let white = oklch(1.0, 0.0, 0.0).to_rgba();
    assert!(close(white.r, 1.0) && close(white.g, 1.0) && close(white.b, 1.0));
    let black = oklch(0.0, 0.0, 0.0).to_rgba();
    assert!(close(black.r, 0.0) && close(black.g, 0.0) && close(black.b, 0.0));
}

#[test]
fn converts_a_known_colour() {
    // oklch(0.6724 0.1308 38.8) is the Nerve Dark primary, ≈ #d97757.
    let ember = oklch(0.6724, 0.1308, 38.8).to_rgba();
    assert!(close(ember.r, 0xd9 as f32 / 255.0), "r = {}", ember.r);
    assert!(close(ember.g, 0x77 as f32 / 255.0), "g = {}", ember.g);
    assert!(close(ember.b, 0x57 as f32 / 255.0), "b = {}", ember.b);
}

#[test]
fn mixing_with_transparent_keeps_the_colour() {
    let primary = oklch(0.6, 0.13, 40.0);
    let transparent = Oklch {
        l: 0.0,
        c: 0.0,
        h: 0.0,
        alpha: 0.0,
    };
    let mixed = primary.mix(0.12, transparent);
    assert!(close(mixed.l, 0.6) && close(mixed.c, 0.13) && close(mixed.alpha, 0.12));
}
