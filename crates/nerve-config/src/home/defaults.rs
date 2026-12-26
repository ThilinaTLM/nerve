//! `defaultSettings` and `defaultUserConfiguration`, captured from the reference contracts.

use std::sync::LazyLock;

use serde_json::Value;

fn embedded(text: &str) -> Value {
    // The assets are generated from the contracts; a test parses them.
    serde_json::from_str(text).unwrap_or_default()
}

pub static SETTINGS: LazyLock<Value> =
    LazyLock::new(|| embedded(include_str!("../../assets/defaults/settings.json")));

pub static USER_CONFIGURATION: LazyLock<Value> = LazyLock::new(|| {
    embedded(include_str!(
        "../../assets/defaults/user-configuration.json"
    ))
});
