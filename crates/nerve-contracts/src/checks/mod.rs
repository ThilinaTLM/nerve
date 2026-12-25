//! The checks and transforms of schemas that the constraints of a type cannot
//! say, named by `#[contract(check = "..")]` and `#[contract(preprocess = "..")]`.
//!
//! A check runs when the rest of the value was accepted, as `.refine` and
//! `.superRefine` do. It sees the normalized value and may rewrite it.

pub(crate) mod agent;
pub(crate) mod core;
pub(crate) mod domains;
pub(crate) mod extensions;
pub(crate) mod permissions;
pub(crate) mod tools;
pub(crate) mod wire;

use serde_json::Value;

/// The string at `key`, or "".
fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Present and not an empty string: JavaScript truthiness of a string field.
fn filled(value: &Value, key: &str) -> bool {
    !text(value, key).is_empty()
}
