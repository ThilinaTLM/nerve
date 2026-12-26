//! Shared by the golden tests: reads a file written by `golden/generate.mjs`.

use serde::de::DeserializeOwned;

pub fn golden<T: DeserializeOwned>(json: &str) -> T {
    serde_json::from_str(json).expect("golden file")
}

/// Reports all differences at once, which shows the rule behind them.
pub fn assert_none(failures: Vec<String>) {
    assert!(
        failures.is_empty(),
        "{} differences from Node:\n{}",
        failures.len(),
        failures
            .iter()
            .take(25)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
