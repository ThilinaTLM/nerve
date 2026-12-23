//! Combining what several browser tabs store under one key, so that a tab
//! writes only what it changed.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

/// `ours`, changed from `base`, brought onto `theirs`, which another tab
/// stored since. Objects combine entry by entry (one draft each); of anything
/// else, and of an entry both changed, ours stays.
pub fn merge(base: Option<&Value>, ours: &Value, theirs: &Value) -> Value {
    let (Value::Object(ours_map), Value::Object(theirs_map)) = (ours, theirs) else {
        return if base == Some(ours) { theirs } else { ours }.clone();
    };
    let empty = Map::new();
    let base = base.and_then(Value::as_object).unwrap_or(&empty);
    let mut merged = theirs_map.clone();
    merged.retain(|key, _| ours_map.contains_key(key) || !base.contains_key(key));
    for (key, value) in ours_map {
        if base.get(key) != Some(value) {
            merged.insert(key.clone(), value.clone());
        }
    }
    Value::Object(merged)
}

/// The entries that differ between two objects.
pub fn changed_entries(before: Option<&Value>, after: &Value) -> BTreeSet<String> {
    let empty = Map::new();
    let before = before.and_then(Value::as_object).unwrap_or(&empty);
    let after = after.as_object().unwrap_or(&empty);
    before
        .keys()
        .chain(after.keys())
        .filter(|key| before.get(*key) != after.get(*key))
        .cloned()
        .collect()
}

#[cfg(test)]
#[path = "tests/merge.rs"]
mod tests;
