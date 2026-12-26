//! Whitespace, case, normalization and UTF-8 decoding as JavaScript and Node do them.

use std::borrow::Cow;

use icu_normalizer::ComposingNormalizerBorrowed;

/// The set of `String.prototype.trim` and of `\s`: it has U+FEFF and lacks U+0085,
/// unlike `char::is_whitespace`.
pub fn is_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t'..='\r'
            | ' '
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    )
}

/// `s.trim()`.
pub fn trim(s: &str) -> &str {
    s.trim_matches(is_whitespace)
}

/// `s.trimStart()`.
pub fn trim_start(s: &str) -> &str {
    s.trim_start_matches(is_whitespace)
}

/// `s.trimEnd()`.
pub fn trim_end(s: &str) -> &str {
    s.trim_end_matches(is_whitespace)
}

/// `s.toLowerCase()` (also `toLocaleLowerCase()` in the `en-US` locale).
pub fn to_lower_case(s: &str) -> String {
    map_known(s, str::to_lowercase, |c| {
        matches!(
            c,
            '\u{a7dd}' | '\u{a7e2}' | '\u{ab6c}' | '\u{ab6d}' | '\u{1df40}'..='\u{1dfff}'
        )
    })
}

/// `s.toUpperCase()` (also `toLocaleUpperCase()` in the `en-US` locale).
pub fn to_upper_case(s: &str) -> String {
    map_known(s, str::to_uppercase, |c| {
        matches!(
            c,
            '\u{277}' | '\u{27c}' | '\u{ab4b}' | '\u{ab4c}' | '\u{1df40}'..='\u{1dfff}'
        )
    })
}

/// Applies `map`, but keeps the characters that only Rust's newer Unicode data gives a
/// case mapping, which Node 24 leaves alone.
fn map_known(s: &str, map: fn(&str) -> String, unknown: fn(char) -> bool) -> String {
    if !s.contains(unknown) {
        return map(s);
    }
    s.split_inclusive(unknown)
        .map(|part| match part.chars().next_back() {
            Some(last) if unknown(last) => {
                map(&part[..part.len() - last.len_utf8()]) + last.encode_utf8(&mut [0; 4])
            }
            _ => map(part),
        })
        .collect()
}

/// `s.normalize("NFC")`.
pub fn nfc(s: &str) -> Cow<'_, str> {
    ComposingNormalizerBorrowed::new_nfc().normalize(s)
}

/// `buffer.toString("utf8")`: each invalid sequence becomes U+FFFD and a BOM stays.
pub fn decode_utf8(bytes: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(bytes)
}

/// Decodes UTF-8 that arrives in chunks, as `StringDecoder` and streaming `TextDecoder` do:
/// a character split between chunks is kept until it is complete.
#[derive(Debug, Default)]
pub struct Utf8Decoder {
    pending: Vec<u8>,
    strip_bom: bool,
}

impl Utf8Decoder {
    /// Like `StringDecoder` and `stream.setEncoding("utf8")`: a leading BOM stays.
    pub fn new() -> Self {
        Self::default()
    }

    /// Like `new TextDecoder()`: a leading BOM is removed.
    pub fn stripping_bom() -> Self {
        Self {
            pending: Vec::new(),
            strip_bom: true,
        }
    }

    /// `decoder.write(chunk)` or `decode(chunk, { stream: true })`.
    pub fn push(&mut self, chunk: &[u8]) -> String {
        let mut bytes = std::mem::take(&mut self.pending);
        bytes.extend_from_slice(chunk);
        let mut out = String::with_capacity(bytes.len());
        let mut rest = bytes.as_slice();
        while !rest.is_empty() {
            match std::str::from_utf8(rest) {
                Ok(text) => {
                    out.push_str(text);
                    break;
                }
                Err(error) => {
                    let (valid, after) = rest.split_at(error.valid_up_to());
                    // `valid` ends where the error begins.
                    out.push_str(&String::from_utf8_lossy(valid));
                    match error.error_len() {
                        Some(bad) => {
                            out.push('\u{fffd}');
                            rest = &after[bad..];
                        }
                        None => {
                            self.pending = after.to_vec();
                            break;
                        }
                    }
                }
            }
        }
        if self.strip_bom && !out.is_empty() {
            self.strip_bom = false;
            if out.starts_with('\u{feff}') {
                out.remove(0);
            }
        }
        out
    }

    /// `decoder.end()`: an incomplete character becomes one U+FFFD.
    pub fn finish(&mut self) -> String {
        if std::mem::take(&mut self.pending).is_empty() {
            String::new()
        } else {
            "\u{fffd}".to_owned()
        }
    }
}
