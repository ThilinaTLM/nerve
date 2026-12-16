//! OKLCH/OKLab colour math, so themes are derived exactly like `ui-kit`'s
//! `theme.css`: lightness steps (`oklch(from … calc(l + step) c h)`) and
//! `color-mix(in oklab, …)`.

use gpui::{Hsla, Rgba};

/// A colour in OKLCH with straight alpha. Hue is in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oklch {
    pub l: f32,
    pub c: f32,
    pub h: f32,
    pub alpha: f32,
}

/// Shorthand for an opaque `oklch(l c h)`.
pub const fn oklch(l: f32, c: f32, h: f32) -> Oklch {
    Oklch {
        l,
        c,
        h,
        alpha: 1.0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Oklab {
    l: f32,
    a: f32,
    b: f32,
    alpha: f32,
}

impl Oklch {
    /// `oklch(from self calc(l + delta) c h)`.
    pub fn lighten(self, delta: f32) -> Self {
        Self {
            l: (self.l + delta).clamp(0.0, 1.0),
            ..self
        }
    }

    /// `color-mix(in oklab, self share, other)`: `share` of `self`, the rest `other`.
    pub fn mix(self, share: f32, other: Oklch) -> Oklch {
        let a = self.to_oklab();
        let b = other.to_oklab();
        // Premultiplied interpolation, as CSS Color 4 specifies for color-mix.
        let alpha = a.alpha * share + b.alpha * (1.0 - share);
        if alpha <= 0.0 {
            return Oklch {
                l: 0.0,
                c: 0.0,
                h: 0.0,
                alpha: 0.0,
            };
        }
        let mixed = Oklab {
            l: (a.l * a.alpha * share + b.l * b.alpha * (1.0 - share)) / alpha,
            a: (a.a * a.alpha * share + b.a * b.alpha * (1.0 - share)) / alpha,
            b: (a.b * a.alpha * share + b.b * b.alpha * (1.0 - share)) / alpha,
            alpha,
        };
        mixed.to_oklch()
    }

    /// `color-mix(in oklab, self share, transparent)`: the same colour at `share` alpha.
    pub fn alpha(self, share: f32) -> Oklch {
        Oklch {
            alpha: self.alpha * share,
            ..self
        }
    }

    fn to_oklab(self) -> Oklab {
        let h = self.h.to_radians();
        Oklab {
            l: self.l,
            a: self.c * h.cos(),
            b: self.c * h.sin(),
            alpha: self.alpha,
        }
    }

    pub fn to_rgba(self) -> Rgba {
        let lab = self.to_oklab();
        let l_ = lab.l + 0.396_337_78 * lab.a + 0.215_803_76 * lab.b;
        let m_ = lab.l - 0.105_561_346 * lab.a - 0.063_854_17 * lab.b;
        let s_ = lab.l - 0.089_484_18 * lab.a - 1.291_485_5 * lab.b;
        let (l, m, s) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
        let r = 4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s;
        let g = -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s;
        let b = -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s;
        Rgba {
            r: encode_srgb(r),
            g: encode_srgb(g),
            b: encode_srgb(b),
            a: self.alpha,
        }
    }

    pub fn to_hsla(self) -> Hsla {
        self.to_rgba().into()
    }
}

impl Oklab {
    fn to_oklch(self) -> Oklch {
        let c = (self.a * self.a + self.b * self.b).sqrt();
        let h = self.b.atan2(self.a).to_degrees().rem_euclid(360.0);
        Oklch {
            l: self.l,
            c,
            h,
            alpha: self.alpha,
        }
    }
}

fn encode_srgb(linear: f32) -> f32 {
    let v = if linear <= 0.003_130_8 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    v.clamp(0.0, 1.0)
}

impl From<Oklch> for Hsla {
    fn from(value: Oklch) -> Self {
        value.to_hsla()
    }
}

#[cfg(test)]
mod tests {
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
}
