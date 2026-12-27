//! JavaScript URL component encoding and `URLSearchParams`.

use std::fmt::Write;

fn percent_encode(text: &str, keep: impl Fn(u8) -> bool) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || keep(byte) {
            out.push(byte.into());
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// `encodeURIComponent(text)`.
pub fn encode_uri_component(text: &str) -> String {
    percent_encode(text, |b| b"-_.!~*'()".contains(&b))
}

/// `encodeURI(text)`.
pub fn encode_uri(text: &str) -> String {
    percent_encode(text, |b| b"-_.!~*'();/?:@&=+$,#".contains(&b))
}

fn hex_byte(bytes: &[u8], at: usize) -> Option<u8> {
    let pair = bytes.get(at..at + 2)?;
    let digit = |b: u8| char::from(b).to_digit(16);
    Some((digit(pair[0])? * 16 + digit(pair[1])?) as u8)
}

/// `decodeURIComponent(text)`; `None` where JavaScript throws `URIError`.
pub fn decode_uri_component(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            out.push(hex_byte(bytes, at + 1)?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// `new URLSearchParams(pairs).toString()`: spaces become `+`.
pub fn serialize_search_params<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    let encode = |text: &str| {
        text.split(' ')
            .map(|part| percent_encode(part, |b| b"*-._".contains(&b)))
            .collect::<Vec<_>>()
            .join("+")
    };
    pairs
        .into_iter()
        .map(|(name, value)| format!("{}={}", encode(name), encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

/// The entries of `new URLSearchParams(query)`: a leading `?` is ignored, `+` is a space
/// and a bad `%` escape stays as written. Node has a quirk that is kept: when a part has a
/// `%XX` escape but is not valid `decodeURIComponent` input, only the low byte of each
/// other code unit survives, so non-ASCII text in it is garbled.
pub fn parse_search_params(query: &str) -> Vec<(String, String)> {
    let decode = |text: &str| {
        let text = text.replace('+', " ");
        let bytes = text.as_bytes();
        let escaped =
            (0..bytes.len()).any(|at| bytes[at] == b'%' && hex_byte(bytes, at + 1).is_some());
        if !escaped {
            return text;
        }
        if let Some(decoded) = decode_uri_component(&text) {
            return decoded;
        }
        // As `querystring.unescapeBuffer`: escapes are recognized on whole code units,
        // and each unit that is written loses its high byte.
        let units: Vec<u16> = text.encode_utf16().collect();
        let digit = |at: usize| {
            units
                .get(at)
                .and_then(|&unit| char::from_u32(unit.into()))
                .and_then(|c| c.to_digit(16))
        };
        let mut out = Vec::with_capacity(units.len());
        let mut at = 0;
        while at < units.len() {
            match (units[at] == u16::from(b'%'), digit(at + 1), digit(at + 2)) {
                (true, Some(high), Some(low)) => {
                    out.push((high * 16 + low) as u8);
                    at += 3;
                }
                _ => {
                    out.push(units[at] as u8);
                    at += 1;
                }
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    };
    query
        .strip_prefix('?')
        .unwrap_or(query)
        .split('&')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (name, value) = part.split_once('=').unwrap_or((part, ""));
            (decode(name), decode(value))
        })
        .collect()
}
