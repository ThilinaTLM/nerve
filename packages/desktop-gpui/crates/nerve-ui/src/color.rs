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
#[path = "tests/color.rs"]
mod tests;
