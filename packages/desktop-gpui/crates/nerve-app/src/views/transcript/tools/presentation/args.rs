//! Tool arguments from every source the transcript has: the exact arguments,
//! the JSON text still streaming in, and the bounded preview of a stored call.
//! Ported from `tools/lifecycle/argument-source.ts` (partial decoding, secret
//! redaction); same key lookup order and the same tolerance for cut-off text.

use serde_json::{Map, Value};

const MAX_PARTIAL_VALUE_CHARS: usize = 24_000;
const MAX_FALLBACK_ITEMS: usize = 12;
const MAX_FALLBACK_VALUE_CHARS: usize = 240;

/// Lines and UTF-8 bytes of a string value (`stringMetrics`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StringMetrics {
    pub lines: usize,
    pub bytes: usize,
}

/// One argument with its value formatted for display; secrets are redacted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructuredEntry {
    pub key: String,
    pub value: String,
    pub redacted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ArgSource {
    text: String,
    /// Non-empty records: exact arguments, the streamed text once it parses,
    /// the stored preview, in that order.
    records: Vec<Map<String, Value>>,
}

fn plain_record(value: &Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map.clone(),
        _ => Map::new(),
    }
}

/// A record from a value, or from JSON text holding one.
fn parse_record(value: &Value) -> Map<String, Value> {
    match value {
        Value::String(text) => parse_text_record(text),
        other => plain_record(other),
    }
}

fn parse_text_record(text: &str) -> Map<String, Value> {
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

impl ArgSource {
    pub fn new(args: Option<&Map<String, Value>>, text: Option<&str>, preview: &Value) -> Self {
        let text = text.unwrap_or_default().to_string();
        let streamed = parse_text_record(&text);
        let records = [
            args.cloned().unwrap_or_default(),
            streamed,
            parse_record(preview),
        ]
        .into_iter()
        .filter(|record| !record.is_empty())
        .collect();
        Self { text, records }
    }

    /// Only the streamed text (an object fragment of a streamed array).
    fn from_text(text: &str) -> Self {
        Self::new(None, Some(text), &Value::Null)
    }

    fn from_record(record: Map<String, Value>) -> Self {
        Self {
            text: String::new(),
            records: if record.is_empty() {
                Vec::new()
            } else {
                vec![record]
            },
        }
    }

    /// Exact or fully streamed arguments; false while the JSON is partial.
    pub fn complete(&self) -> bool {
        !self.records.is_empty()
    }

    pub fn value(&self, key: &str) -> Option<Value> {
        for record in &self.records {
            if let Some(value) = record.get(key) {
                return Some(value.clone());
            }
        }
        let string = partial_strings(&self.text, key).into_iter().next();
        partial_scalar(&self.text, key, string.map(|s| s.value))
    }

    pub fn string(&self, key: &str) -> Option<String> {
        match self.value(key)? {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn string_metrics(&self, key: &str) -> Option<StringMetrics> {
        for record in &self.records {
            let Some(value) = record.get(key) else {
                continue;
            };
            let Value::String(s) = value else {
                return None;
            };
            return Some(StringMetrics {
                lines: if s.is_empty() {
                    0
                } else {
                    s.split('\n').count()
                },
                bytes: s.len(),
            });
        }
        partial_strings(&self.text, key)
            .into_iter()
            .next()
            .map(|d| d.metrics)
    }

    pub fn number(&self, key: &str) -> Option<f64> {
        self.value(key)?.as_f64().filter(|n| n.is_finite())
    }

    pub fn boolean(&self, key: &str) -> Option<bool> {
        self.value(key)?.as_bool()
    }

    pub fn array(&self, key: &str) -> Option<Vec<Value>> {
        match self.value(key)? {
            Value::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn record(&self, key: &str) -> Option<Map<String, Value>> {
        match self.value(key)? {
            Value::Object(map) => Some(map),
            _ => None,
        }
    }

    pub fn object_keys(&self, key: &str) -> Vec<String> {
        self.record(key)
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default()
    }

    /// String items of an array, also while the array is still streaming.
    pub fn strings(&self, key: &str) -> Option<Vec<String>> {
        if let Some(Value::Array(items)) = self.value(key) {
            let strings: Vec<String> = items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
            return if !strings.is_empty() {
                Some(strings)
            } else if items.is_empty() {
                Some(Vec::new())
            } else {
                None
            };
        }
        let Some(start) = find_key_then(&self.text, key, b'[') else {
            let partial: Vec<String> = partial_strings(&self.text, key)
                .into_iter()
                .map(|d| d.value)
                .collect();
            return (!partial.is_empty()).then_some(partial);
        };
        let bytes = self.text.as_bytes();
        let mut cursor = start;
        let mut partial = Vec::new();
        while cursor < bytes.len() {
            while cursor < bytes.len()
                && (bytes[cursor].is_ascii_whitespace() || bytes[cursor] == b',')
            {
                cursor += 1;
            }
            if bytes.get(cursor) != Some(&b'"') {
                break;
            }
            cursor += 1;
            let begin = cursor;
            cursor = string_end(&self.text, begin);
            partial.push(decode_partial_string(&self.text[begin..cursor]).value);
            cursor += 1;
        }
        (!partial.is_empty()).then_some(partial)
    }

    /// Object-array entries from exact arguments or an incomplete streamed
    /// array.
    pub fn object_array_sources(&self, key: &str, limit: usize) -> Vec<ArgSource> {
        for record in &self.records {
            let Some(value) = record.get(key) else {
                continue;
            };
            let Value::Array(items) = value else {
                return Vec::new();
            };
            return items
                .iter()
                .take(limit)
                .map(|item| ArgSource::from_record(plain_record(item)))
                .collect();
        }
        object_array_fragments(&self.text, key, limit)
            .iter()
            .map(|fragment| ArgSource::from_text(fragment))
            .collect()
    }

    /// Every argument as a display string, secrets redacted.
    pub fn structured_entries(&self, limit: usize) -> Vec<StructuredEntry> {
        if let Some(record) = self.records.first() {
            return record
                .iter()
                .take(limit)
                .map(|(key, value)| {
                    let formatted = redact_structured_value(key, value);
                    let shown = if formatted.chars().count() > MAX_FALLBACK_VALUE_CHARS {
                        let cut: String = formatted
                            .chars()
                            .take(MAX_FALLBACK_VALUE_CHARS - 1)
                            .collect();
                        format!("{cut}…")
                    } else {
                        formatted.clone()
                    };
                    StructuredEntry {
                        key: key.clone(),
                        redacted: formatted == "[redacted]",
                        value: shown,
                    }
                })
                .collect();
        }
        let mut keys: Vec<String> = Vec::new();
        for key in text_keys(&self.text) {
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        keys.into_iter()
            .take(limit)
            .map(|key| {
                let string = partial_strings(&self.text, &key).into_iter().next();
                let value = partial_scalar(&self.text, &key, string.map(|s| s.value));
                let formatted = match &value {
                    Some(value) => redact_structured_value(&key, value),
                    // Cut off before its value: nothing to show yet.
                    None if is_suspicious_key(&key) => "[redacted]".to_string(),
                    None => "[unavailable]".to_string(),
                };
                StructuredEntry {
                    redacted: formatted == "[redacted]",
                    value: formatted,
                    key,
                }
            })
            .collect()
    }
}

// --- partial JSON text ----------------------------------------------------

struct Decoded {
    value: String,
    metrics: StringMetrics,
}

fn hex4(chars: &[char]) -> Option<u32> {
    if chars.len() < 4 || !chars[..4].iter().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(&chars[..4].iter().collect::<String>(), 16).ok()
}

/// Decodes only complete escape and code point units of a JSON string body
/// that may be cut off; keeps a bounded suffix.
fn decode_partial_string(text: &str) -> Decoded {
    let chars: Vec<char> = text.chars().collect();
    let mut value = String::new();
    let mut lines = 0usize;
    let mut bytes = 0usize;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        i += 1;
        let unit = if c == '\\' {
            let Some(&escaped) = chars.get(i) else { break };
            i += 1;
            if escaped == 'u' {
                let Some(code) = hex4(&chars[i..]) else { break };
                i += 4;
                if (0xD800..=0xDBFF).contains(&code) {
                    if chars.get(i) == Some(&'\\') && chars.get(i + 1) == Some(&'u') {
                        let Some(low) = hex4(&chars[i + 2..]) else {
                            break;
                        };
                        if !(0xDC00..=0xDFFF).contains(&low) {
                            break;
                        }
                        i += 6;
                        let combined = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                        match char::from_u32(combined) {
                            Some(ch) => ch,
                            None => break,
                        }
                    } else {
                        break;
                    }
                } else if (0xDC00..=0xDFFF).contains(&code) {
                    continue;
                } else {
                    match char::from_u32(code) {
                        Some(ch) => ch,
                        None => break,
                    }
                }
            } else {
                match escaped {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    'b' => '\u{8}',
                    'f' => '\u{c}',
                    '"' => '"',
                    '\\' => '\\',
                    '/' => '/',
                    _ => break,
                }
            }
        } else {
            c
        };
        lines = lines.max(1) + usize::from(unit == '\n');
        bytes += unit.len_utf8();
        value.push(unit);
    }
    let count = value.chars().count();
    if count > MAX_PARTIAL_VALUE_CHARS {
        value = value
            .chars()
            .skip(count - MAX_PARTIAL_VALUE_CHARS)
            .collect();
    }
    Decoded {
        value,
        metrics: StringMetrics { lines, bytes },
    }
}

/// Byte index of the closing quote of a string body starting at `begin`, or
/// the end of the text.
fn string_end(text: &str, begin: usize) -> usize {
    let bytes = text.as_bytes();
    let mut escaped = false;
    let mut i = begin;
    while i < bytes.len() {
        let b = bytes[i];
        if !escaped && b == b'"' {
            return i;
        }
        escaped = !escaped && b == b'\\';
        i += 1;
    }
    bytes.len()
}

fn skip_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

/// Finds `"key"\s*:\s*<next>` from `from`; returns (match start, index after
/// the `next` byte) for the first occurrence.
fn find_key_from(text: &str, key: &str, next: u8, from: usize) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let needle = format!("\"{key}\"");
    let mut pos = from;
    while let Some(found) = text.get(pos..)?.find(&needle) {
        let start = pos + found;
        let mut i = skip_ws(bytes, start + needle.len());
        if bytes.get(i) == Some(&b':') {
            i = skip_ws(bytes, i + 1);
            if bytes.get(i) == Some(&next) {
                return Some((start, i + 1));
            }
        }
        pos = start + 1;
        while pos < text.len() && !text.is_char_boundary(pos) {
            pos += 1;
        }
    }
    None
}

/// Index after `"key": <next>` for the first occurrence.
fn find_key_then(text: &str, key: &str, next: u8) -> Option<usize> {
    find_key_from(text, key, next, 0).map(|(_, after)| after)
}

/// The decoded string values of every `"key": "…"` in the text.
fn partial_strings(text: &str, key: &str) -> Vec<Decoded> {
    let mut values = Vec::new();
    let mut pos = 0;
    while let Some((_, start)) = find_key_from(text, key, b'"', pos) {
        let end = string_end(text, start);
        values.push(decode_partial_string(&text[start..end]));
        pos = end + 1;
        if pos > text.len() {
            break;
        }
    }
    values
}

/// A string value, else a boolean or number written after `"key":`.
fn partial_scalar(text: &str, key: &str, string: Option<String>) -> Option<Value> {
    if let Some(string) = string {
        return Some(Value::String(string));
    }
    let bytes = text.as_bytes();
    let needle = format!("\"{key}\"");
    let mut pos = 0;
    while let Some(found) = text.get(pos..)?.find(&needle) {
        let start = pos + found;
        let mut i = skip_ws(bytes, start + needle.len());
        if bytes.get(i) == Some(&b':') {
            i = skip_ws(bytes, i + 1);
            let rest = &text[i..];
            if rest.starts_with("true") {
                return Some(Value::Bool(true));
            }
            if rest.starts_with("false") {
                return Some(Value::Bool(false));
            }
            if let Some(number) = scan_number(rest) {
                return number_value(number);
            }
        }
        pos = start + 1;
        while pos < text.len() && !text.is_char_boundary(pos) {
            pos += 1;
        }
    }
    None
}

/// `-?(\d+\.?\d*|\.\d+)` at the start of `text`.
fn scan_number(text: &str) -> Option<&str> {
    let b = text.as_bytes();
    let mut i = usize::from(b.first() == Some(&b'-'));
    let digits = |mut j: usize| {
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        j
    };
    let int_end = digits(i);
    if int_end > i {
        i = int_end;
        if b.get(i) == Some(&b'.') {
            i = digits(i + 1);
        }
        Some(&text[..i])
    } else if b.get(i) == Some(&b'.') {
        let frac_end = digits(i + 1);
        (frac_end > i + 1).then(|| &text[..frac_end])
    } else {
        None
    }
}

fn number_value(text: &str) -> Option<Value> {
    let n: f64 = text.parse().ok()?;
    if !n.is_finite() {
        return None;
    }
    if n.fract() == 0.0 && n.abs() < 9e15 {
        Some(Value::from(n as i64))
    } else {
        Some(Value::from(n))
    }
}

/// The text of each object of the array `key` (the last may be cut off).
fn object_array_fragments(text: &str, key: &str, limit: usize) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut array_start = None;
    let mut in_string = false;
    let mut escaped = false;
    let mut string_start = 0;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
                if decode_partial_string(&text[string_start..i]).value == key {
                    let mut cursor = skip_ws(bytes, i + 1);
                    if bytes.get(cursor) == Some(&b':') {
                        cursor = skip_ws(bytes, cursor + 1);
                        if bytes.get(cursor) == Some(&b'[') {
                            array_start = Some(cursor);
                            break;
                        }
                    }
                }
            }
        } else if b == b'"' {
            in_string = true;
            string_start = i + 1;
        }
        i += 1;
    }
    let Some(array_start) = array_start else {
        return Vec::new();
    };
    let mut fragments = Vec::new();
    let mut array_depth = 1;
    let mut object_depth = 0;
    let mut object_start: Option<usize> = None;
    in_string = false;
    escaped = false;
    let mut i = array_start + 1;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'[' => array_depth += 1,
            b']' => {
                array_depth -= 1;
                if array_depth == 0 {
                    break;
                }
            }
            b'{' => {
                if object_depth == 0 && array_depth == 1 {
                    object_start = Some(i);
                }
                if object_start.is_some() {
                    object_depth += 1;
                }
            }
            b'}' => {
                if let Some(start) = object_start {
                    object_depth -= 1;
                    if object_depth == 0 {
                        fragments.push(text[start..=i].to_string());
                        object_start = None;
                        if fragments.len() >= limit {
                            break;
                        }
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    if let Some(start) = object_start
        && fragments.len() < limit
    {
        fragments.push(text[start..].to_string());
    }
    fragments
}

/// Every `"name":` of the text, in order (`"([^"\\]{1,80})"\s*:`).
fn text_keys(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut keys = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() && bytes[j] != b'"' && bytes[j] != b'\\' {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'"' && j > start {
                let name = &text[start..j];
                let count = name.chars().count();
                let k = skip_ws(bytes, j + 1);
                if (1..=80).contains(&count) && bytes.get(k) == Some(&b':') {
                    keys.push(name.to_string());
                    i = k + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    keys
}

// --- redaction -------------------------------------------------------------

pub fn js_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e21 {
        format!("{n:.0}")
    } else {
        n.to_string()
    }
}

fn scalar_text(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => n.as_f64().filter(|n| n.is_finite()).map(js_number),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn format_safe_value(value: &Value) -> Option<String> {
    match value {
        Value::Null => Some("null".to_string()),
        Value::Array(items) => {
            let scalars: Vec<String> = items.iter().filter_map(scalar_text).collect();
            if scalars.len() == items.len() {
                Some(scalars.join(", "))
            } else {
                Some(format!(
                    "{} {}",
                    items.len(),
                    if items.len() == 1 { "item" } else { "items" }
                ))
            }
        }
        Value::Object(map) => Some(if map.is_empty() {
            "empty object".to_string()
        } else {
            format!(
                "fields: {}",
                map.keys().cloned().collect::<Vec<_>>().join(", ")
            )
        }),
        other => scalar_text(other),
    }
}

pub fn is_suspicious_key(key: &str) -> bool {
    let squashed: String = key
        .to_ascii_lowercase()
        .chars()
        .filter(|c| *c != '_' && *c != '-')
        .collect();
    [
        "apikey",
        "accesstoken",
        "authorization",
        "authtoken",
        "bearer",
        "cookie",
        "credential",
        "password",
        "privatekey",
        "secret",
        "session",
        "token",
    ]
    .iter()
    .any(|needle| squashed.contains(needle))
}

pub fn is_suspicious_value(value: &str) -> bool {
    let value = value.trim();
    let lower = value.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("bearer")
        && rest.starts_with(char::is_whitespace)
    {
        let token = rest.trim_start();
        if !token.is_empty() && !token.contains(char::is_whitespace) {
            return true;
        }
    }
    let token_chars = |s: &str| {
        s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    };
    for prefix in ["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "sk_", "pk_"] {
        if let Some(rest) = lower.strip_prefix(prefix)
            && rest.chars().count() >= 16
            && token_chars(rest)
        {
            return true;
        }
    }
    value.chars().count() >= 40
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '_' | '-'))
}

/// A value for display; `[redacted]` for secret-looking keys and values.
pub fn redact_structured_value(key: &str, value: &Value) -> String {
    if is_suspicious_key(key) {
        return "[redacted]".to_string();
    }
    let formatted = format_safe_value(value).unwrap_or_else(|| "[unavailable]".to_string());
    if is_suspicious_value(&formatted) {
        "[redacted]".to_string()
    } else {
        formatted
    }
}

pub const DEFAULT_ENTRY_LIMIT: usize = MAX_FALLBACK_ITEMS;

#[cfg(test)]
#[path = "tests/args.rs"]
mod tests;
