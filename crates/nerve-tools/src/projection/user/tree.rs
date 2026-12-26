//! A preview under construction. JavaScript objects keep keys whose value is `undefined`
//! until they are serialized, and those keys count towards the preview limits.

use serde_json::{Map, Value};

#[derive(Debug, Clone)]
pub enum Node {
    Undefined,
    /// Anything but an object or array.
    Leaf(Value),
    Array(Vec<Node>),
    Object(Vec<(String, Node)>),
}

impl From<Value> for Node {
    fn from(value: Value) -> Self {
        match value {
            Value::Array(values) => Self::Array(values.into_iter().map(Self::from).collect()),
            Value::Object(map) => Self::Object(entries(map)),
            leaf => Self::Leaf(leaf),
        }
    }
}

impl From<Option<Value>> for Node {
    fn from(value: Option<Value>) -> Self {
        value.map_or(Self::Undefined, Self::from)
    }
}

/// `Object.entries`: array indexes first in numeric order, then insertion order.
fn entries(map: Map<String, Value>) -> Vec<(String, Node)> {
    let index = |key: &str| {
        key.parse::<u32>()
            .ok()
            .filter(|n| *n != u32::MAX && n.to_string() == key)
    };
    let mut entries: Vec<(String, Node)> = map
        .into_iter()
        .map(|(key, value)| (key, Node::from(value)))
        .collect();
    if entries.iter().any(|(key, _)| index(key).is_some()) {
        entries.sort_by_key(|(key, _)| index(key).map_or((1, 0), |n| (0, n)));
    }
    entries
}

/// `{ ...object, [key]: value }`: an existing key keeps its place.
pub fn set(object: &mut Vec<(String, Node)>, key: &str, value: impl Into<Node>) {
    let value = value.into();
    match object.iter_mut().find(|(existing, _)| existing == key) {
        Some(entry) => entry.1 = value,
        None => object.push((key.to_owned(), value)),
    }
}

/// An object from the given fields, `undefined` for absent ones.
pub fn object<const N: usize>(fields: [(&str, Node); N]) -> Vec<(String, Node)> {
    fields
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
}
