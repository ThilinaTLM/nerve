//! How one application log record reads: the parts of its row, its details
//! and the text "Copy" puts on the clipboard (the web's `log-entry.ts`).

use nerve_client::contracts::ApplicationLogRecord;
use serde_json::Value;

const SUMMARY_PRIORITY: [&str; 14] = [
    "operation",
    "repository",
    "repoDir",
    "relativePath",
    "command",
    "toolName",
    "model",
    "provider",
    "method",
    "path",
    "status",
    "outcome",
    "mode",
    "attempt",
];
const SUMMARY_ATTRIBUTE_LIMIT: usize = 3;
const SUMMARY_VALUE_LIMIT: usize = 96;
const DETAIL_VALUE_LIMIT: usize = 4_000;

/// A labelled value of a record.
#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub label: String,
    pub value: String,
}

fn entry(label: impl Into<String>, value: impl Into<String>) -> Entry {
    Entry {
        label: label.into(),
        value: value.into(),
    }
}

/// The ids the record is about.
pub fn references(log: &ApplicationLogRecord) -> Vec<Entry> {
    [
        ("request", &log.request_id),
        ("project", &log.project_id),
        ("conversation", &log.conversation_id),
        ("agent", &log.agent_id),
        ("run", &log.run_id),
        ("tool call", &log.tool_call_id),
        ("launch", &log.launch_id),
    ]
    .into_iter()
    .filter_map(|(label, value)| {
        let value = value.as_ref().filter(|v| !v.is_empty())?;
        Some(entry(label, value))
    })
    .collect()
}

pub fn context_entries(log: &ApplicationLogRecord) -> Vec<Entry> {
    log.context
        .iter()
        .flatten()
        .map(|(key, value)| entry(humanize(key), format_value(value, DETAIL_VALUE_LIMIT)))
        .collect()
}

/// Up to three short values of the context to show in the row itself.
pub fn summary_attributes(log: &ApplicationLogRecord) -> Vec<Entry> {
    let Some(context) = &log.context else {
        return Vec::new();
    };
    let keys = SUMMARY_PRIORITY
        .iter()
        .copied()
        .filter(|key| context.contains_key(*key))
        .chain(
            context
                .keys()
                .map(String::as_str)
                .filter(|key| !SUMMARY_PRIORITY.contains(key)),
        );
    let message = log.message.to_lowercase();
    keys.filter_map(|key| {
        let value = &context[key];
        if value.is_object() || value.is_array() {
            return None;
        }
        let formatted = format_value(value, SUMMARY_VALUE_LIMIT);
        let normalized = formatted.trim().to_lowercase();
        if normalized.chars().count() > 1 && message.contains(&normalized) {
            return None;
        }
        Some(entry(humanize(key), formatted))
    })
    .take(SUMMARY_ATTRIBUTE_LIMIT)
    .collect()
}

pub fn error_entries(log: &ApplicationLogRecord) -> Vec<Entry> {
    let Some(error) = &log.error else {
        return Vec::new();
    };
    let first = match error.name.as_deref().filter(|n| !n.is_empty()) {
        Some(name) => format!("{name}: {}", error.message),
        None => error.message.clone(),
    };
    let mut entries = vec![entry("error", truncate(&first, DETAIL_VALUE_LIMIT))];
    for (label, value) in [("cause", &error.cause), ("stack", &error.stack)] {
        if let Some(value) = value.as_deref().filter(|v| !v.is_empty()) {
            entries.push(entry(label, truncate(value, DETAIL_VALUE_LIMIT)));
        }
    }
    entries
}

pub fn has_detail(log: &ApplicationLogRecord) -> bool {
    log.error.is_some()
        || log.context.as_ref().is_some_and(|c| !c.is_empty())
        || !references(log).is_empty()
}

/// The record as text, details indented under its first line.
pub fn format(log: &ApplicationLogRecord) -> String {
    let duration = log
        .duration_ms
        .map_or_else(String::new, |ms| format!(" {ms}ms"));
    let mut lines = vec![format!(
        "{} {} {}/{} {}{duration}",
        log.ts,
        log.level.to_string().to_uppercase(),
        log.source,
        log.component,
        log.message
    )];
    for item in references(log)
        .into_iter()
        .chain(context_entries(log))
        .chain(error_entries(log))
    {
        lines.push(format!(
            "  {}: {}",
            item.label,
            item.value.replace('\n', "\n    ")
        ));
    }
    lines.join("\n")
}

/// Records as "Copy loaded logs" writes them.
pub fn serialize(logs: &[ApplicationLogRecord]) -> String {
    logs.iter().map(format).collect::<Vec<_>>().join("\n\n")
}

fn format_value(value: &Value, limit: usize) -> String {
    let text = match value {
        Value::String(text) => text.clone(),
        other => serde_json::to_string_pretty(other).unwrap_or_else(|_| other.to_string()),
    };
    truncate(&text, limit)
}

/// `relativePath` and `repo_dir` as words.
fn humanize(key: &str) -> String {
    let mut out = String::new();
    let mut previous = ' ';
    for c in key.chars() {
        if c == '_' || c == '-' {
            if !matches!(previous, '_' | '-') {
                out.push(' ');
            }
        } else {
            if c.is_ascii_uppercase()
                && (previous.is_ascii_lowercase() || previous.is_ascii_digit())
            {
                out.push(' ');
            }
            out.extend(c.to_lowercase());
        }
        previous = c;
    }
    out
}

fn truncate(value: &str, limit: usize) -> String {
    if value.chars().count() <= limit {
        return value.to_string();
    }
    let mut cut: String = value.chars().take(limit.saturating_sub(1)).collect();
    cut.push('…');
    cut
}
