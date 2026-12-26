//! JavaScript numbers are doubles.

use crate::text;

/// `String(value)`: `1`, `1.5`, `1e+21`, `-0` as `0`, `NaN`, `Infinity`.
pub fn to_js_string(value: f64) -> String {
    ryu_js::Buffer::new().format(value).to_owned()
}

/// `value.toFixed(digits)`; `digits` is capped at 100 (JavaScript throws above it).
pub fn to_fixed(value: f64, digits: u8) -> String {
    if !value.is_finite() || value.abs() >= 1e21 {
        return to_js_string(value);
    }
    ryu_js::Buffer::new()
        .format_to_fixed(value, digits.min(100))
        .to_owned()
}

/// `Math.round(value)`: halves go towards positive infinity (`-2.5` gives `-2`), unlike
/// `f64::round`.
pub fn math_round(value: f64) -> f64 {
    let floor = value.floor();
    let rounded = if value - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    };
    if rounded == 0.0 {
        rounded.copysign(value)
    } else {
        rounded
    }
}

/// `Number(text)` for a string: trimmed, empty is 0, `0x`/`0o`/`0b` without a sign,
/// `Infinity`, otherwise a decimal literal; `NaN` for everything else.
pub fn parse_number(input: &str) -> f64 {
    let s = text::trim(input);
    if s.is_empty() {
        return 0.0;
    }
    for (lower, upper, radix) in [("0x", "0X", 16), ("0o", "0O", 8), ("0b", "0B", 2)] {
        if let Some(digits) = s.strip_prefix(lower).or_else(|| s.strip_prefix(upper)) {
            return parse_radix(digits, radix);
        }
    }
    let unsigned = s.strip_prefix(['+', '-']).unwrap_or(s);
    if unsigned == "Infinity" {
        return if s.starts_with('-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    // Rust also accepts `inf` and `nan`; its other decimal syntax is the same.
    if !unsigned
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-'))
    {
        return f64::NAN;
    }
    s.parse().unwrap_or(f64::NAN)
}

/// Digits of a power-of-two radix, rounded once (to even) as JavaScript does.
fn parse_radix(digits: &str, radix: u32) -> f64 {
    if digits.is_empty() {
        return f64::NAN;
    }
    let bits = radix.trailing_zeros();
    let mut mantissa: u64 = 0;
    let mut exponent: i32 = 0;
    let mut sticky = false;
    for c in digits.chars() {
        let Some(digit) = c.to_digit(radix) else {
            return f64::NAN;
        };
        for shift in (0..bits).rev() {
            let bit = u64::from((digit >> shift) & 1);
            if mantissa < 1 << 54 {
                mantissa = (mantissa << 1) | bit;
            } else {
                exponent = exponent.saturating_add(1);
                sticky |= bit == 1;
            }
        }
    }
    // With 55 bits the lowest one is below the rounding position, so it can carry `sticky`.
    (mantissa | u64::from(sticky)) as f64 * 2f64.powi(exponent)
}

/// `formatByteSize` of `@nervekit/tools`: `512 B`, `1.5 KB`, `20.0 MB`.
pub fn format_byte_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{} KB", to_fixed(bytes as f64 / 1024.0, 1))
    } else {
        format!("{} MB", to_fixed(bytes as f64 / 1_048_576.0, 1))
    }
}
