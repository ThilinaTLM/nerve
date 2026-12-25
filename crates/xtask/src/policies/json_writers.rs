//! Backend JSON is written as `JSON.stringify` writes it (numbers, key order),
//! through `nerve_compat::json` or `json_response`. Serde's writers differ.

const BACKEND: [&str; 9] = [
    "config",
    "core",
    "extensions",
    "pi",
    "protocol",
    "server",
    "storage",
    "tools",
    "workspace",
];
const REFUSED: [&str; 5] = [
    "serde_json::to_string",
    "serde_json::to_vec",
    "serde_json::to_writer",
    "axum::Json",
    "Json(json!",
];
/// Ends a line, or stands on the line above, that may use one anyway.
const ALLOW: &str = "// json-writers: allow";

pub fn violations(file: &str, text: &str) -> Vec<String> {
    let checked = BACKEND
        .iter()
        .any(|name| file.starts_with(&format!("crates/nerve-{name}/src/")))
        && file.ends_with(".rs")
        && !file.contains("/tests/")
        && !file.ends_with("/testing.rs");
    if !checked {
        return Vec::new();
    }
    let mut allowed = false;
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let marked = line.contains(ALLOW);
        if !marked && !allowed {
            if let Some(name) = REFUSED.iter().find(|name| line.contains(*name)) {
                let at = index + 1;
                found.push(format!(
                    "line {at}: `{name}`; write with `nerve_compat::json` or `json_response`"
                ));
            }
        }
        allowed = marked && line.trim_start().starts_with("//");
    }
    found
}

#[cfg(test)]
#[path = "tests/json_writers.rs"]
mod tests;
