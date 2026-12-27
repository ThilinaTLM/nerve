//! `mcp.tools.search`: ranking tools and the one-line shape of their arguments.

use regex::Regex;
use serde_json::{Map, Value, json};
use std::sync::LazyLock;

pub(super) const DEFAULT_LIMIT: u64 = 10;
pub(super) const MAX_LIMIT: u64 = 50;
const SUMMARY_MAX: usize = 200;
const ARGUMENTS_MAX: usize = 400;
const MAX_DEPTH: usize = 2;
const MAX_ENUM: usize = 6;

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("pattern")
}

static LOWER_UPPER: LazyLock<Regex> = LazyLock::new(|| pattern(r"([\p{Ll}\p{N}])(\p{Lu})"));
static ACRONYM: LazyLock<Regex> = LazyLock::new(|| pattern(r"(\p{Lu})(\p{Lu}\p{Ll})"));
static SEPARATOR: LazyLock<Regex> = LazyLock::new(|| pattern(r"[^\p{L}\p{N}]+"));
static SENTENCE_END: LazyLock<Regex> = LazyLock::new(|| pattern(r"[.!?](\s|$)"));
static IDENTIFIER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z_$][0-9A-Za-z_$]*$"));

/// Lowercase words of a name: split on separators and camelCase.
fn words(text: &str) -> Vec<String> {
    let split = LOWER_UPPER.replace_all(text, "$1 $2");
    let split = ACRONYM.replace_all(&split, "$1 $2").to_lowercase();
    SEPARATOR
        .split(&split)
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

/// `weight` for an exact word, 60% of it for a prefix, 0 when no word matches.
fn field_score(field: &[String], word: &str, weight: u32) -> u32 {
    if field.iter().any(|w| w == word) {
        weight
    } else if field.iter().any(|w| w.starts_with(word)) {
        weight * 6 / 10
    } else {
        0
    }
}

fn title(tool: &Value) -> Option<&str> {
    tool["title"]
        .as_str()
        .or_else(|| tool["annotations"]["title"].as_str())
}

fn field<'a>(tool: &'a Value, key: &str) -> &'a str {
    tool[key].as_str().unwrap_or_default()
}

/// 0 when some query word matches nowhere. A word scores its best field: name above title
/// above server above description.
fn score(tool: &Value, query: &[String]) -> u32 {
    let fields = [
        (words(field(tool, "name")), 100),
        (words(title(tool).unwrap_or_default()), 50),
        (words(field(tool, "server")), 20),
        (words(field(tool, "description")), 10),
    ];
    let mut total = 0;
    for word in query {
        let best = fields
            .iter()
            .map(|(words, weight)| field_score(words, word, *weight))
            .max()
            .unwrap_or(0);
        if best == 0 {
            return 0;
        }
        total += best;
    }
    total
}

/// Tools matching every word of `query`, best first; ties by server, then tool name.
pub(super) fn rank(tools: Vec<Value>, query: &str) -> Vec<Value> {
    let query = words(query);
    if query.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(u32, Value)> = tools
        .into_iter()
        .map(|tool| (score(&tool, &query), tool))
        .filter(|(score, _)| *score > 0)
        .collect();
    let units = |tool: &Value, key| field(tool, key).encode_utf16().collect::<Vec<_>>();
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| units(&a.1, "server").cmp(&units(&b.1, "server")))
            .then_with(|| units(&a.1, "name").cmp(&units(&b.1, "name")))
    });
    scored.into_iter().map(|(_, tool)| tool).collect()
}

/// At most `max` UTF-16 units, ending in `…` when cut.
fn capped(text: &str, max: usize) -> String {
    if nerve_compat::utf16::len(text) <= max {
        return text.to_string();
    }
    let head = nerve_compat::utf16::truncate(text, max - 1);
    format!("{}…", nerve_compat::text::trim_end(head))
}

/// The description's first sentence.
fn summarize(description: &str) -> String {
    let flat = description
        .split(nerve_compat::text::is_whitespace)
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if flat.is_empty() {
        return "(no description)".to_string();
    }
    let sentence = SENTENCE_END
        .find(&flat)
        .map_or(flat.as_str(), |end| &flat[..end.start() + 1]);
    capped(sentence, SUMMARY_MAX)
}

fn render_properties(schema: &Value, depth: usize) -> String {
    let empty = Map::new();
    let properties = schema["properties"].as_object().unwrap_or(&empty);
    let required = schema["required"].as_array();
    properties
        .iter()
        .map(|(name, property)| {
            let key = if IDENTIFIER.is_match(name) {
                name.clone()
            } else {
                Value::from(name.as_str()).to_string()
            };
            let optional = if required.is_some_and(|r| r.iter().any(|n| n == name.as_str())) {
                ""
            } else {
                "?"
            };
            format!("{key}{optional}: {}", render_type(property, depth))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn union(parts: impl Iterator<Item = String>, separator: &str) -> String {
    let mut unique: Vec<String> = Vec::new();
    for part in parts {
        if !unique.contains(&part) {
            unique.push(part);
        }
    }
    unique.join(separator)
}

fn render_type(schema: &Value, depth: usize) -> String {
    let Some(object) = schema.as_object() else {
        return "unknown".to_string();
    };
    if let Some(values) = schema["enum"].as_array() {
        let values: Vec<String> = values
            .iter()
            .map(nerve_compat::json::stringify_value)
            .collect();
        return if values.len() > MAX_ENUM {
            format!("{} | …", values[..MAX_ENUM].join(" | "))
        } else if values.is_empty() {
            "never".to_string()
        } else {
            values.join(" | ")
        };
    }
    if let Some(value) = object.get("const") {
        return nerve_compat::json::stringify_value(value);
    }
    for keyword in ["anyOf", "oneOf"] {
        if let Some(options) = schema[keyword].as_array().filter(|o| !o.is_empty()) {
            return union(options.iter().map(|o| render_type(o, depth)), " | ");
        }
    }
    if let Some(all) = schema["allOf"].as_array().filter(|a| !a.is_empty()) {
        return union(all.iter().map(|o| render_type(o, depth)), " & ");
    }
    if let Some(types) = schema["type"].as_array() {
        return union(
            types.iter().map(|kind| {
                let mut narrowed = schema.clone();
                narrowed["type"] = kind.clone();
                render_type(&narrowed, depth)
            }),
            " | ",
        );
    }
    match schema["type"].as_str() {
        Some("array") => {
            let item = render_type(&schema["items"], depth);
            if item.contains(['|', '&']) && !item.starts_with(['{', '(']) {
                format!("({item})[]")
            } else {
                format!("{item}[]")
            }
        }
        Some("object") => render_object(schema, depth),
        Some(kind @ ("string" | "number" | "integer" | "boolean" | "null")) => kind.to_string(),
        _ if schema["properties"].is_object() => render_object(schema, depth),
        _ if schema["$ref"].is_string() => "object".to_string(),
        _ => "unknown".to_string(),
    }
}

fn render_object(schema: &Value, depth: usize) -> String {
    match schema["properties"].as_object() {
        Some(properties) if !properties.is_empty() && depth < MAX_DEPTH => {
            format!("{{ {} }}", render_properties(schema, depth + 1))
        }
        _ => "object".to_string(),
    }
}

/// An input schema on one line: `owner: string, repo: string, body?: string`.
fn render_arguments(schema: &Value) -> String {
    capped(&render_properties(schema, 0), ARGUMENTS_MAX)
}

/// What `tools.search` returns: enough to write the call.
pub(super) fn to_match(tool: &Value) -> Value {
    let mut found = json!({ "server": tool["server"], "name": tool["name"] });
    if let Some(title) = title(tool).filter(|t| !t.is_empty()) {
        found["title"] = title.into();
    }
    found["summary"] = summarize(field(tool, "description")).into();
    found["arguments"] = render_arguments(&tool["inputSchema"]).into();
    found
}

#[cfg(test)]
#[path = "tests/mcp_search.rs"]
mod tests;
