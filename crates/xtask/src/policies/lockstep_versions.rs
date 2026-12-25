//! One version for everything that is released; it states extension
//! compatibility.

use serde_json::Value;

use crate::js::VERSION;

/// The manifests of `packages/` that are still released from this branch.
const PUBLISHED: [&str; 3] = [
    "packages/extension-api/package.json",
    "packages/extension-sdk/package.json",
    "packages/ui-kit/package.json",
];

pub fn violation(file: &str, text: &str) -> Option<String> {
    if let Some(crate_name) = file
        .strip_prefix("crates/")
        .and_then(|rest| rest.strip_suffix("/Cargo.toml"))
    {
        return (!text.contains("\nversion.workspace = true"))
            .then(|| format!("`{crate_name}` must take the workspace version"));
    }
    let js = file.starts_with("js/") && file.ends_with("/package.json");
    // Manifests of a built bundle only set the module type.
    if !(js && file.matches('/').count() == 2 || PUBLISHED.contains(&file)) {
        return None;
    }
    let manifest: Value = serde_json::from_str(text).unwrap_or_default();
    (manifest["version"] != VERSION).then(|| format!("version must be {VERSION}"))
}

#[cfg(test)]
#[path = "tests/lockstep_versions.rs"]
mod tests;
