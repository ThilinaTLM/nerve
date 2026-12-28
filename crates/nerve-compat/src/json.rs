//! `JSON.parse`, `JSON.stringify` and the two canonical forms that digests are built from.

use serde::Serialize;
use serde_json::{Map, Number, Value};

use crate::{number, order};

/// `JSON.parse(text)`, including text with lone surrogate escapes, which `serde_json`
/// rejects: each becomes U+FFFD. Duplicate keys keep the first position and the last value.
///
/// Differences: nesting deeper than 127 and numbers beyond the double range are errors.
pub fn parse(text: &str) -> serde_json::Result<Value> {
    serde_json::from_str(&replace_lone_surrogates(text))
}

/// JSON text with every unpaired `\uD800`..`\uDFFF` escape replaced by `\ufffd`, for
/// decoding straight into a type or a `RawValue`.
pub fn replace_lone_surrogates(text: &str) -> std::borrow::Cow<'_, str> {
    fn escape_at(bytes: &[u8], at: usize) -> Option<u16> {
        let escape = bytes.get(at..at + 6)?;
        if &escape[..2] != b"\\u" || !escape[2..].iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        u16::from_str_radix(std::str::from_utf8(&escape[2..]).ok()?, 16).ok()
    }

    let bytes = text.as_bytes();
    let mut lone = Vec::new();
    let mut at = 0;
    // A backslash occurs only inside strings in valid JSON, so no other parsing is needed.
    while at < bytes.len() {
        if bytes[at] != b'\\' {
            at += 1;
            continue;
        }
        match escape_at(bytes, at) {
            Some(0xd800..=0xdbff) if matches!(escape_at(bytes, at + 6), Some(0xdc00..=0xdfff)) => {
                at += 12;
            }
            Some(0xd800..=0xdfff) => {
                lone.push(at);
                at += 6;
            }
            _ => at += 2,
        }
    }
    if lone.is_empty() {
        return text.into();
    }
    let mut out = text.to_owned();
    for at in lone {
        out.replace_range(at..at + 6, "\\ufffd");
    }
    out.into()
}

/// `JSON.stringify(value)`: integer-like keys first, JavaScript number format. Struct
/// fields keep declaration order; `undefined` is a field skipped by serde. Errors only if
/// `value` cannot be represented (for example a map with non-string keys).
pub fn stringify<T: Serialize + ?Sized>(value: &T) -> serde_json::Result<String> {
    Ok(stringify_value(&serde_json::to_value(value)?))
}

/// `JSON.stringify(value, null, 2)`, without a final newline.
pub fn stringify_pretty<T: Serialize + ?Sized>(value: &T) -> serde_json::Result<String> {
    let value = serde_json::to_value(value)?;
    let mut out = String::new();
    write(&mut out, &value, &Style::Pretty, 0);
    Ok(out)
}

/// [`stringify`] for a value that is already a [`Value`].
pub fn stringify_value(value: &Value) -> String {
    let mut out = String::new();
    stringify_into(&mut out, value);
    out
}

/// Appends [`stringify_value`] to `out`.
pub fn stringify_into(out: &mut String, value: &Value) {
    write(out, value, &Style::Compact, 0);
}

/// The permission policy's `canonicalJson`: keys ordered by `localeCompare`. Stored
/// approval hashes depend on it; do not mix it up with [`canonical_by_code_units`].
pub fn canonical_by_locale(value: &Value) -> String {
    let mut out = String::new();
    write(&mut out, value, &Style::ByLocale, 0);
    out
}

/// Keys ordered by UTF-16 code units, without reordering integer-like keys: admission's
/// `canonicalDigest` and the MCP entry digest. A [`Value`] cannot hold the non-finite
/// numbers that `canonicalDigest` refuses; check for them before building one.
///
/// The launch catalog revision is different: it is [`stringify`] of an object rebuilt in
/// sorted order, so integer-like keys come first there.
pub fn canonical_by_code_units(value: &Value) -> String {
    let mut out = String::new();
    write(&mut out, value, &Style::ByCodeUnits, 0);
    out
}

/// `JSON.stringify(text)` for a string.
pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    write_string(&mut out, text);
    out
}

#[derive(PartialEq)]
enum Style {
    Compact,
    Pretty,
    ByLocale,
    ByCodeUnits,
}

/// The index of an "array index" key, which JavaScript objects list first and in order.
fn array_index(key: &str) -> Option<u32> {
    let canonical = key == "0"
        || (!key.starts_with('0') && !key.is_empty() && key.bytes().all(|b| b.is_ascii_digit()));
    key.parse().ok().filter(|&n| canonical && n != u32::MAX)
}

/// The entries in the order of `Object.entries`.
fn js_entries(map: &Map<String, Value>) -> Vec<(&String, &Value)> {
    let mut indices = Vec::new();
    let mut others = Vec::with_capacity(map.len());
    for (key, value) in map {
        match array_index(key) {
            Some(index) => indices.push((index, (key, value))),
            None => others.push((key, value)),
        }
    }
    if indices.is_empty() {
        return others;
    }
    indices.sort_by_key(|(index, _)| *index);
    indices
        .into_iter()
        .map(|(_, entry)| entry)
        .chain(others)
        .collect()
}

fn write(out: &mut String, value: &Value, style: &Style, depth: usize) {
    let newline = |out: &mut String, depth: usize| {
        if *style == Style::Pretty {
            out.push('\n');
            out.extend(std::iter::repeat_n("  ", depth));
        }
    };
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
        Value::Number(value) => write_number(out, value),
        Value::String(value) => write_string(out, value),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                newline(out, depth + 1);
                write(out, item, style, depth + 1);
            }
            if !items.is_empty() {
                newline(out, depth);
            }
            out.push(']');
        }
        Value::Object(map) => {
            let mut entries = js_entries(map);
            // Stable, so canonically equivalent keys keep their order, as in JavaScript.
            match style {
                Style::ByLocale => entries.sort_by(|a, b| order::locale_compare(a.0, b.0)),
                Style::ByCodeUnits => entries.sort_by(|a, b| order::compare_code_units(a.0, b.0)),
                Style::Compact | Style::Pretty => {}
            }
            out.push('{');
            for (index, (key, item)) in entries.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                newline(out, depth + 1);
                write_string(out, key);
                out.push(':');
                if *style == Style::Pretty {
                    out.push(' ');
                }
                write(out, item, style, depth + 1);
            }
            if !entries.is_empty() {
                newline(out, depth);
            }
            out.push('}');
        }
    }
}

/// Whole numbers as JavaScript sees them: `1`, `1.0` and `1e3` alike.
/// `serde_json`'s `as_u64` and `as_i64` answer `None` for a number written
/// with a fraction or an exponent.
pub trait WholeNumber {
    fn whole_u64(&self) -> Option<u64>;
    fn whole_i64(&self) -> Option<i64>;
}

impl WholeNumber for Value {
    fn whole_u64(&self) -> Option<u64> {
        self.as_u64().or_else(|| {
            let n = whole(self)?;
            (n >= 0.0 && n < u64::MAX as f64).then_some(n as u64)
        })
    }

    fn whole_i64(&self) -> Option<i64> {
        self.as_i64().or_else(|| {
            let n = whole(self)?;
            (n >= i64::MIN as f64 && n < i64::MAX as f64).then_some(n as i64)
        })
    }
}

fn whole(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.fract() == 0.0)
}

fn write_number(out: &mut String, value: &Number) {
    const SAFE: u64 = 1 << 53;
    if let Some(n) = value.as_i64().filter(|n| n.unsigned_abs() <= SAFE) {
        out.push_str(&n.to_string());
    } else {
        // Every other `Number` converts to a finite double, rounded as JavaScript reads it.
        let n = value.as_f64().unwrap_or(f64::NAN);
        out.push_str(&number::to_js_string(n));
    }
}

fn write_string(out: &mut String, text: &str) {
    use std::fmt::Write;
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '\0'..='\u{1f}' => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            _ => out.push(c),
        }
    }
    out.push('"');
}
