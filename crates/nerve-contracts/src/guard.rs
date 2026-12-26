//! What a published notice may carry (`events/bounded-public-data.ts`). It runs
//! before a notice reaches a client.

use serde_json::Value;

use crate::Guard;

const MAX_BYTES: usize = 64 * 1024;
const MAX_CONTENT_BYTES: usize = 1024 * 1024;
/// UTF-16 code units; payloads with model text have no such limit.
const MAX_STRING_CHARS: usize = 16_384;
const MAX_DEPTH: usize = 12;
const MAX_ENTRIES: usize = 256;

const SECRETS: [&str; 13] = [
    "authorization",
    "cookie",
    "credential",
    "password",
    "passwd",
    "secret",
    "token",
    "apikey",
    "api_key",
    "api-key",
    "privatekey",
    "private_key",
    "private-key",
];

/// The first reason `data` may not be published.
pub fn check_public(data: &Value, guard: Guard) -> Result<(), String> {
    let (max_bytes, max_chars) = match guard {
        Guard::Public => (MAX_BYTES, Some(MAX_STRING_CHARS)),
        Guard::Content => (MAX_CONTENT_BYTES, None),
    };
    let bytes = nerve_compat::json::stringify(data)
        .map_err(|_| "public data must be JSON-safe".to_owned())?
        .len();
    if bytes > max_bytes {
        return Err(format!("public data may not exceed {max_bytes} bytes"));
    }
    check(data, 0, max_chars).map_err(str::to_owned)
}

/// A secret word that stands alone between `_`, `-` or the ends of the key.
fn secret_like(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    let bound = |c: Option<char>| c.is_none_or(|c| c == '_' || c == '-');
    SECRETS.iter().any(|word| {
        key.match_indices(word).any(|(at, _)| {
            bound(key[..at].chars().next_back()) && bound(key[at + word.len()..].chars().next())
        })
    })
}

/// `scheme://user@`.
fn credential_url(text: &str) -> bool {
    let Some((scheme, rest)) = text.split_once("://") else {
        return false;
    };
    let scheme_ok = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'));
    let authority = rest
        .split(|c: char| c == '/' || nerve_compat::text::is_whitespace(c))
        .next()
        .unwrap_or("");
    scheme_ok && authority.contains('@')
}

fn check(value: &Value, depth: usize, max_chars: Option<usize>) -> Result<(), &'static str> {
    if depth > MAX_DEPTH {
        return Err("public data is too deep");
    }
    match value {
        Value::String(text) => {
            if max_chars.is_some_and(|max| nerve_compat::utf16::len(text) > max) {
                return Err("public text is too long");
            }
            if credential_url(text) {
                return Err("credential-bearing URLs are forbidden");
            }
        }
        Value::Array(items) => {
            if items.len() > MAX_ENTRIES {
                return Err("public arrays are too large");
            }
            for item in items {
                check(item, depth + 1, max_chars)?;
            }
        }
        Value::Object(map) => {
            if map.len() > MAX_ENTRIES {
                return Err("public objects are too large");
            }
            for (key, item) in map {
                if secret_like(key) {
                    return Err("secret-like public data keys are forbidden");
                }
                check(item, depth + 1, max_chars)?;
            }
        }
        _ => {}
    }
    Ok(())
}
