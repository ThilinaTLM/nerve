//! A change in words (the web's `profile-summary.ts`).

use serde_json::Value;

use super::changes::Change;
use crate::composer::settings::ThinkingLevel;
use crate::settings::tools::model::settings_summary;

/// The names the page has for what a change points at.
pub struct Names<'a> {
    pub model: &'a dyn Fn(&str, &str) -> String,
    pub permission: &'a dyn Fn(&str) -> String,
    pub profile: &'a dyn Fn(&str) -> String,
}

/// The value of one change in words ("Supervised", "On · after approval: Coding").
pub fn value_text(change: &Change, names: &Names) -> String {
    let value = &change.value;
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    match change.key.as_str() {
        "model" => {
            let name = match value["model"].as_object() {
                Some(m) => (names.model)(
                    m.get("provider").and_then(Value::as_str).unwrap_or(""),
                    m.get("modelId").and_then(Value::as_str).unwrap_or(""),
                ),
                None => "Default".to_string(),
            };
            match value["thinking"].as_str().and_then(ThinkingLevel::from_key) {
                Some(level) => format!("{name} ({})", level.short_label()),
                None => name,
            }
        }
        "compaction" => {
            if value["auto"] == false {
                return "Off".to_string();
            }
            let trigger = if value["profile"] == "custom" {
                format!("At {}%", value["customTriggerPercent"])
            } else {
                value["profile"]
                    .as_str()
                    .unwrap_or("Use settings")
                    .to_string()
            };
            match value["triggerTokenLimit"].as_f64() {
                Some(limit) => format!("{trigger} · {}k", limit / 1000.),
                None => trigger,
            }
        }
        "permission" => (names.permission)(&text(value)),
        "instructions" => text(value),
        key => {
            let on = |v: bool| if v { "On" } else { "Off" }.to_string();
            let Some(tool) = key.strip_prefix("tool:") else {
                return on(value.as_bool() == Some(true));
            };
            let settings = settings_summary(tool, value, names.profile);
            if tool == "bash" {
                return settings.unwrap_or_default();
            }
            let state = on(value["enabled"] == true);
            match settings {
                Some(settings) => format!("{state} · {settings}"),
                None => state,
            }
        }
    }
}

/// A list row's status line: the first two changes in short, then how many
/// more. Instructions are long text, so they only count.
pub fn summary(changes: &[Change], names: &Names) -> String {
    if changes.is_empty() {
        return "Uses your defaults".to_string();
    }
    let mut parts: Vec<String> = changes
        .iter()
        .filter(|c| c.key != "instructions")
        .take(2)
        .map(|c| {
            let value = value_text(c, names);
            let short = value.split(" · ").next().unwrap_or("");
            format!("{} {short}", c.title())
        })
        .collect();
    let rest = changes.len() - parts.len();
    if rest > 0 {
        let s = if rest == 1 { "" } else { "s" };
        parts.push(format!("{rest} more change{s}"));
    }
    parts.join(" · ")
}

#[cfg(test)]
#[path = "tests/summary.rs"]
mod tests;
