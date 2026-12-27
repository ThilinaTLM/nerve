//! The calling convention: one argument, either a bare string (only when `bare` names
//! the option it stands for) or an options object. Unknown option names are rejected,
//! so aliases from other APIs fail with the list of valid names.

use super::error::SdkError;
use serde_json::{Map, Value};

pub fn parse_options(
    method: &str,
    args: &[Value],
    bare: Option<&str>,
    options: &[&str],
) -> Result<Map<String, Value>, SdkError> {
    let bad = |message: String| Err(SdkError::argument(message));
    if args.len() > 1 {
        let expected = bare
            .map(|b| format!("a {b} string or "))
            .unwrap_or_default();
        return bad(format!(
            "{method} takes one argument ({expected}an options object), got {}.",
            args.len()
        ));
    }
    let parsed = match args.first() {
        None | Some(Value::Null) => Map::new(),
        Some(value @ (Value::String(_) | Value::Number(_))) => {
            let Some(bare) = bare else {
                return bad(format!(
                    "{method} takes an options object: {{ {} }}.",
                    options.join(", ")
                ));
            };
            let text = match value {
                Value::Number(n) => nerve_compat::number::to_js_string(n.as_f64().unwrap_or(0.0)),
                other => other.as_str().unwrap_or_default().to_string(),
            };
            Map::from_iter([(bare.to_string(), Value::String(text))])
        }
        Some(Value::Object(object)) => object.clone(),
        Some(_) => return bad(format!("{method} takes an options object.")),
    };
    if let Some(unknown) = parsed.keys().find(|key| !options.contains(&key.as_str())) {
        return bad(format!(
            "{method} has no option '{unknown}'; valid options: {}.",
            options.join(", ")
        ));
    }
    Ok(parsed)
}

/// A non-empty string option (numbers are accepted as their text; strings are trimmed).
pub fn non_empty_string(value: Option<&Value>, name: &str) -> Result<String, SdkError> {
    let text = match value {
        Some(Value::Number(n)) => nerve_compat::number::to_js_string(n.as_f64().unwrap_or(0.0)),
        Some(Value::String(s)) => nerve_compat::text::trim(s).to_string(),
        _ => String::new(),
    };
    if text.is_empty() {
        return Err(SdkError::argument(format!(
            "{name} must be a non-empty string."
        )));
    }
    Ok(text)
}

fn edit_distance(a: &[u16], b: &[u16]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let current = row[j + 1];
            row[j + 1] = (current + 1)
                .min(row[j] + 1)
                .min(previous + usize::from(x != y));
            previous = current;
        }
    }
    row[b.len()]
}

/// Up to five candidates close to `input` (substring or small edit distance), best first.
pub fn close_matches<'a>(
    input: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Vec<&'a str> {
    let needle = nerve_compat::text::trim(input).to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let needle_units: Vec<u16> = needle.encode_utf16().collect();
    let mut scored: Vec<(usize, &str)> = Vec::new();
    for candidate in candidates {
        if scored.iter().any(|(_, seen)| *seen == candidate) {
            continue;
        }
        let hay = candidate.to_lowercase();
        let score = if hay == needle {
            0
        } else if hay.contains(&needle) || needle.contains(&hay) {
            1
        } else {
            let hay: Vec<u16> = hay.encode_utf16().collect();
            let distance = edit_distance(&needle_units, &hay);
            if distance > (needle_units.len() / 3).max(2) {
                continue;
            }
            1 + distance
        };
        scored.push((score, candidate));
    }
    scored.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(nerve_compat::utf16::len(a.1).cmp(&nerve_compat::utf16::len(b.1)))
            .then_with(|| nerve_compat::order::locale_compare(a.1, b.1))
    });
    scored.into_iter().take(5).map(|(_, c)| c).collect()
}
