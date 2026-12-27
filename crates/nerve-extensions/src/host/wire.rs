//! The plain-data format of the runtime libraries: bytes travel as
//! `{ "$nerve": "bytes", "base64": … }`.

use nerve_compat::base64;
use serde_json::{Value, json};

pub fn bytes(data: &[u8]) -> Value {
    json!({ "$nerve": "bytes", "base64": base64::encode(data) })
}

pub fn as_bytes(value: &Value) -> Option<Vec<u8>> {
    if value["$nerve"] != "bytes" {
        return None;
    }
    value["base64"].as_str().map(base64::decode)
}
