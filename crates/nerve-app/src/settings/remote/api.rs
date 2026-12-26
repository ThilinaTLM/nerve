//! The `/api/access` routes the page calls.

use serde_json::{Value, json};

use crate::settings::api::{Method, Reply, SettingsApi};

pub fn get(api: &dyn SettingsApi, path: &str) -> Reply {
    send(api, "GET", path, json!({}))
}

pub fn send(api: &dyn SettingsApi, verb: &str, path: &str, body: Value) -> Reply {
    api.call(
        Method::Access,
        json!({ "verb": verb, "path": path, "body": body }),
    )
}

/// An id as one path segment.
pub fn segment(id: &str) -> String {
    id.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' => (b as char).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
}
