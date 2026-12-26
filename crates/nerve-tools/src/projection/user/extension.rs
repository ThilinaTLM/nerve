//! What an extension tool's card renders, with list items and their strings bounded.

use nerve_compat::utf16;
use serde_json::{Map, Value};

use super::text::{MAX_PREVIEW_CHARS, PREVIEW_COUNT, first_lines};
use super::tree::{Node, object};

/// Items kept per list or table section (web search returns at most 20).
pub const PREVIEW_ITEMS: usize = 20;
/// Longest string kept inside a section value.
const VALUE_UNITS: usize = 300;

fn bound(value: &Value, hidden: &mut usize) -> Value {
    match value {
        Value::String(text) if utf16::len(text) > VALUE_UNITS => {
            format!("{}…", utf16::slice(text, 0, Some(VALUE_UNITS as i64 - 1))).into()
        }
        Value::Array(values) => {
            *hidden += values.len().saturating_sub(PREVIEW_ITEMS);
            values
                .iter()
                .take(PREVIEW_ITEMS)
                .map(|value| bound(value, hidden))
                .collect()
        }
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, nested)| (key.clone(), bound(nested, hidden)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// A section of `details.sections` in the order of its schema; `None` when it is not one.
fn section(value: &Value, hidden: &mut usize) -> Option<Value> {
    let section = value.as_object()?;
    let id = section.get("id")?.as_str()?;
    let kind = section.get("type")?.as_str()?;
    let id_ok = id.len() <= 32
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    if !id_ok || !["text", "markdown", "links", "table", "artifacts"].contains(&kind) {
        return None;
    }
    if section
        .keys()
        .any(|key| !["id", "type", "label", "value"].contains(&key.as_str()))
    {
        return None;
    }
    let mut output = Map::new();
    output.insert("id".to_owned(), id.into());
    output.insert("type".to_owned(), kind.into());
    if let Some(label) = section.get("label") {
        output.insert("label".to_owned(), label.as_str()?.into());
    }
    if let Some(value) = section.get("value") {
        output.insert("value".to_owned(), bound(value, hidden));
    }
    Some(Value::Object(output))
}

pub struct Extension {
    pub result: Node,
    pub hidden: usize,
    pub noun: &'static str,
}

/// `None` when the result is not an extension tool result.
pub fn preview(result: &Value) -> Option<Extension> {
    let details = result.get("details")?.as_object()?;
    let extension = details.get("extension")?.as_str()?;
    let tool = details.get("tool")?.as_str()?;
    let mut hidden = 0;
    let sections: Vec<Value> = details
        .get("sections")?
        .as_array()?
        .iter()
        .map(|value| section(value, &mut hidden))
        .collect::<Option<_>>()?;
    let content = first_lines(
        result.get("content").and_then(Value::as_str),
        PREVIEW_COUNT,
        MAX_PREVIEW_CHARS,
    );
    let mut kept = object([
        ("extension", Node::from(Value::from(extension))),
        ("tool", Node::from(Value::from(tool))),
        ("sections", Node::from(Value::from(sections))),
    ]);
    if let Some(artifacts) = details.get("artifacts").filter(|a| a.is_array()) {
        kept.push(("artifacts".to_owned(), artifacts.clone().into()));
    }
    let mut preview = object([("details", Node::Object(kept))]);
    if let Some(value) = &content.value {
        preview.push(("content".to_owned(), Value::from(value.clone()).into()));
    }
    Some(Extension {
        result: Node::Object(preview),
        hidden: if hidden > 0 { hidden } else { content.hidden() },
        noun: if hidden > 0 {
            "items"
        } else if content.hidden_lines > 0 {
            "lines"
        } else {
            "characters"
        },
    })
}
