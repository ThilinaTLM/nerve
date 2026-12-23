//! The Tools page's rules (the web's `tool-settings.ts` and
//! `tool-settings-mutation.ts`): the core tools, what applies at each layer,
//! how a set-up reads, and what saving the dialog writes.

use serde_json::{Map, Value, json};

use crate::settings::project_page_diffs::canonical_entries;

#[derive(Debug, PartialEq, Eq)]
pub struct ToolRow {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    /// Always on: only its configuration is offered.
    pub always: bool,
    /// Has a Configure dialog; otherwise its set-up lives in an extension.
    pub configurable: bool,
}

const fn row(
    id: &'static str,
    label: &'static str,
    description: &'static str,
    configurable: bool,
) -> ToolRow {
    ToolRow {
        id,
        label,
        description,
        always: false,
        configurable,
    }
}

pub static ROWS: [ToolRow; 6] = [
    ToolRow {
        always: true,
        ..row(
            "bash",
            "Bash",
            "Run shell commands in the foreground or background.",
            true,
        )
    },
    row(
        "python_exec",
        "Python",
        "Run short Python scripts or files for data work.",
        true,
    ),
    row(
        "quick_script",
        "Quick script",
        "Run short TypeScript scripts that call the enabled extensions and document utilities.",
        false,
    ),
    row(
        "web_fetch",
        "Web fetch",
        "Fetch a URL as readable markdown.",
        false,
    ),
    row(
        "subagents",
        "Sub-agents",
        "Let the main agent delegate to sub-agent profiles.",
        false,
    ),
    row(
        "plan_present",
        "Plan review",
        "Submit a plan for your review before changes.",
        true,
    ),
];

/// The tools an extension adds that have their own switch per profile (the
/// contracts' `capabilityToggleToolNameSchema`).
pub const EXTENSION_TOGGLES: [&str; 1] = ["web_search"];

/// An extension tool's row label: its name as words.
pub fn tool_label(name: &str) -> String {
    let words = name.replace('_', " ");
    let mut chars = words.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// `over` on top of `under`, object by object.
fn merge(under: &mut Value, over: &Value) {
    match (under, over) {
        (Value::Object(under), Value::Object(over)) => {
            for (key, value) in over {
                merge(under.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
        (under, over) => *under = over.clone(),
    }
}

/// A tool's payload (`enabled`, `settings`) with `overrides` on top of
/// `inherited`, lowest first.
pub fn payload(id: &str, inherited: &Value, overrides: &[&Value]) -> Value {
    let mut out = json!({});
    for document in std::iter::once(&inherited).chain(overrides) {
        let tool = &document["tools"][id];
        if tool.is_object() {
            merge(&mut out, tool);
        }
    }
    out
}

fn seconds(ms: &Value) -> String {
    let ms = ms.as_f64().unwrap_or(0.);
    format!("{}", ms / 1000.)
}

/// How a tool is set up, without its on/off state (the switch shows that).
pub fn settings_summary(
    id: &str,
    payload: &Value,
    profile_label: impl Fn(&str) -> String,
) -> Option<String> {
    let s = &payload["settings"];
    match id {
        "bash" => {
            let auto = &s["autoPromotion"];
            let shell = s["shellPath"].as_str().unwrap_or("default shell");
            let limit = if auto["enabled"] == true {
                format!("background after {} s", seconds(&auto["afterMs"]))
            } else {
                format!("timeout {} s", seconds(&s["maxTimeoutMs"]))
            };
            Some(format!("{shell} · {limit}"))
        }
        "python_exec" => Some(
            s["interpreterPath"]
                .as_str()
                .unwrap_or("auto-detect")
                .to_string(),
        ),
        "plan_present" => Some(format!(
            "after approval: {}",
            profile_label(s["approvalProfile"].as_str().unwrap_or(""))
        )),
        _ => None,
    }
}

/// What saving the dialog writes to a layer: the edited payload, and a reset
/// for each of the layer's own choices the form cleared. `own` is what the
/// layer's file chooses.
pub fn mutation(name: &str, value: &Value, own: &Value) -> (Value, Vec<String>) {
    let changes = json!({ "tools": { name: value } });
    let next: Vec<String> = canonical_entries(&changes)
        .into_iter()
        .map(|(pointer, _)| pointer)
        .collect();
    let before = &own["tools"][name];
    let resets = if before.is_object() {
        let mut document = Map::new();
        document.insert(name.to_string(), before.clone());
        canonical_entries(&json!({ "tools": document }))
            .into_iter()
            .filter(|(pointer, _)| !next.contains(pointer))
            .map(|(pointer, _)| format!("/overrides{pointer}"))
            .collect()
    } else {
        Vec::new()
    };
    (changes, resets)
}

/// The dialog's number fields: whole seconds up to `max`.
pub fn whole_seconds(text: &str, max: u64) -> Option<u64> {
    let value: u64 = text.trim().parse().ok()?;
    (1..=max).contains(&value).then_some(value)
}

#[cfg(test)]
#[path = "tests/model.rs"]
mod tests;
