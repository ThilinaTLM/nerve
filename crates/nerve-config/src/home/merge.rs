//! Unknown fields survive an upgrade or a save. Port of `merge.ts`.

use serde_json::Value;

/// Keys that tag the variant of a union value.
const VARIANT_TAGS: [&str; 3] = ["kind", "type", "provider"];

fn is_other_variant(original: &Value, upgraded: &Value) -> bool {
    VARIANT_TAGS.iter().any(|tag| {
        matches!(
            (original[*tag].as_str(), upgraded[*tag].as_str()),
            (Some(a), Some(b)) if a != b
        )
    })
}

/// Applies a partial upgraded shape: objects merge recursively; arrays and scalars are
/// replaced, and so is an object that switches union variant.
pub fn merge_preserving_unknown(original: &Value, upgraded: &Value) -> Value {
    match (original, upgraded) {
        (Value::Object(base), Value::Object(next)) if !is_other_variant(original, upgraded) => {
            let mut result = base.clone();
            for (key, value) in next {
                let merged = merge_preserving_unknown(&original[key.as_str()], value);
                result.insert(key.clone(), merged);
            }
            Value::Object(result)
        }
        _ => upgraded.clone(),
    }
}

/// Recombines a read projection with its raw input: arrays keep the projected length while
/// unknown fields of corresponding elements are preserved.
pub fn merge_parsed_with_raw(raw: &Value, parsed: &Value) -> Value {
    match (raw, parsed) {
        (Value::Array(raw), Value::Array(parsed)) => Value::Array(
            parsed
                .iter()
                .enumerate()
                .map(|(index, value)| {
                    merge_parsed_with_raw(raw.get(index).unwrap_or(&Value::Null), value)
                })
                .collect(),
        ),
        (Value::Object(base), Value::Object(next)) => {
            let mut result = base.clone();
            for (key, value) in next {
                let merged = merge_parsed_with_raw(&raw[key.as_str()], value);
                result.insert(key.clone(), merged);
            }
            Value::Object(result)
        }
        _ => parsed.clone(),
    }
}

#[cfg(test)]
#[path = "tests/merge.rs"]
mod tests;
