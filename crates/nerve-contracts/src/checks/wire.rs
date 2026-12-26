use nerve_compat::json::WholeNumber as _;
use std::collections::HashSet;

use nerve_compat::regex::Regex;
use serde_json::{Value, json};

use crate::shape::Refine;

/// `safeMetadataSchema`.
pub(crate) fn metadata(value: &mut Value, refine: &mut Refine) {
    const MAXIMUM_ENTRIES: usize = 32;
    let Some(entries) = value.as_object() else {
        return;
    };
    if entries.len() > MAXIMUM_ENTRIES {
        refine.add(&format!(
            "metadata may contain at most {MAXIMUM_ENTRIES} entries"
        ));
    }
    let secret = Regex::with_flags(
        r"(?:^|[_-])(authorization|cookie|credential|password|passwd|secret|token|api[_-]?key|private[_-]?key)(?:$|[_-])",
        "i",
    );
    let Ok(secret) = secret else { return };
    for key in entries.keys() {
        if secret.find(key).is_some() {
            refine.add_at("secret-like metadata keys are forbidden", &[json!(key)]);
        }
    }
}

/// Stream lists name each stream once.
pub(crate) fn unique_streams(value: &mut Value, refine: &mut Refine) {
    let mut seen = HashSet::new();
    for (index, entry) in value.as_array().into_iter().flatten().enumerate() {
        if !seen.insert(super::text(entry, "stream").to_owned()) {
            refine.add_at(
                "stream subscriptions must not contain duplicate streams",
                &[json!(index), json!("stream")],
            );
        }
    }
}

/// `eventBatchDataSchema`.
pub(crate) fn event_batch(value: &mut Value, refine: &mut Refine) {
    let Some(events) = value.get("events").and_then(Value::as_array) else {
        return;
    };
    let (Some(first), Some(last)) = (events.first(), events.last()) else {
        if !value["firstSeq"].is_null() || !value["lastSeq"].is_null() {
            refine.add_at(
                "empty event batches must use null firstSeq and lastSeq",
                &[json!("firstSeq")],
            );
        }
        return;
    };
    for (index, pair) in events.windows(2).enumerate() {
        let next = pair[0]["seq"].whole_u64().map(|seq| seq + 1);
        if pair[1]["seq"].whole_u64() != next {
            refine.add_at(
                "event batch events must use consecutive seq values",
                &[json!("events"), json!(index + 1), json!("seq")],
            );
        }
    }
    if value["firstSeq"] != first["seq"] {
        refine.add_at(
            "firstSeq must match the first event seq",
            &[json!("firstSeq")],
        );
    }
    if value["lastSeq"] != last["seq"] {
        refine.add_at("lastSeq must match the last event seq", &[json!("lastSeq")]);
    }
}
