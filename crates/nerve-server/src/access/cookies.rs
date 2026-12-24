//! The device session cookie and the local token cookie.

use axum::http::{HeaderMap, header};

pub const SESSION: &str = "nerve_session";
pub const SECURE_SESSION: &str = "__Host-nerve_session";
pub const LOCAL_TOKEN: &str = "nerve_token";

/// A `%` escape that is not two hex digits, or bytes that are not UTF-8. The
/// old server answered 500; so does this one.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("URI malformed")]
pub struct MalformedCookie;

/// `name=value` pairs of every `Cookie` header, percent-decoded; the last wins.
pub fn parse(headers: &HeaderMap) -> Result<Vec<(String, String)>, MalformedCookie> {
    let mut cookies = Vec::new();
    for value in headers.get_all(header::COOKIE) {
        let value = String::from_utf8_lossy(value.as_bytes());
        for part in value.split(';') {
            let (name, value) = part.trim().split_once('=').unwrap_or((part.trim(), ""));
            if !name.is_empty() {
                cookies.push((name.to_owned(), decode(value)?));
            }
        }
    }
    Ok(cookies)
}

pub fn get<'a>(cookies: &'a [(String, String)], name: &str) -> Option<&'a str> {
    cookies
        .iter()
        .rev()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

fn decode(value: &str) -> Result<String, MalformedCookie> {
    let mut bytes = Vec::with_capacity(value.len());
    let mut rest = value.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        if byte != b'%' {
            bytes.push(byte);
            rest = tail;
            continue;
        }
        let digit = |b: u8| (b as char).to_digit(16);
        match tail {
            [high, low, after @ ..] => {
                let (high, low) = digit(*high).zip(digit(*low)).ok_or(MalformedCookie)?;
                bytes.push((high * 16 + low) as u8);
                rest = after;
            }
            _ => return Err(MalformedCookie),
        }
    }
    String::from_utf8(bytes).map_err(|_| MalformedCookie)
}

/// `encodeURIComponent`.
fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The session cookie of a device. `expires` is an HTTP date.
pub fn session(credential: &str, expires: &str, secure: bool) -> String {
    let (name, flag) = if secure {
        (SECURE_SESSION, "; Secure")
    } else {
        (SESSION, "")
    };
    format!(
        "{name}={}; Path=/; SameSite=Strict; HttpOnly; Expires={expires}{flag}",
        encode(credential)
    )
}

/// Clears both names; the prefixed one is only accepted with `Secure`.
pub fn clear() -> [String; 2] {
    let expired = "Expires=Thu, 01 Jan 1970 00:00:00 GMT";
    [
        format!("{SESSION}=; Path=/; SameSite=Strict; HttpOnly; {expired}"),
        format!("{SECURE_SESSION}=; Path=/; SameSite=Strict; HttpOnly; Secure; {expired}"),
    ]
}

#[cfg(test)]
#[path = "tests/cookies.rs"]
mod tests;
