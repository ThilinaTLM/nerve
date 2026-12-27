//! The final pass over a preview: bounds text, depth and entries and drops secrets.

use std::sync::LazyLock;

use nerve_compat::regex::Regex;
use nerve_compat::utf16;
use serde_json::{Map, Value};

use super::tree::Node;

pub const NESTED_OMITTED: &str = "[Nested preview omitted; open details.]";

static SECRET_LIKE_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::with_flags(
        r"(?:^|[_-])(authorization|cookie|credential|password|passwd|secret|token|api[_-]?key|private[_-]?key)(?:$|[_-])",
        "i",
    )
    .expect("the pattern is valid")
});
static CREDENTIAL_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::with_flags(r"^[a-z][a-z0-9+.-]*:\/\/[^/\s]*@", "i").expect("the pattern is valid")
});

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_text_bytes: usize,
    pub max_depth: usize,
    pub max_items: usize,
    pub max_entries: usize,
}

/// The budgets shared by the arguments and the result, and what did not fit.
pub struct Pass {
    limits: Limits,
    text_bytes: usize,
    entries: usize,
    pub hidden_chars: usize,
    pub hidden_items: usize,
}

/// An image without its bytes.
pub fn image_placeholder(get: impl Fn(&str) -> Option<Value>) -> Value {
    Value::Object(
        ["type", "assetId", "mimeType"]
            .into_iter()
            .filter_map(|key| get(key).map(|value| (key.to_owned(), value)))
            .collect(),
    )
}

impl Pass {
    pub fn new(limits: Limits) -> Self {
        Self {
            limits,
            text_bytes: 0,
            entries: 0,
            hidden_chars: 0,
            hidden_items: 0,
        }
    }

    /// `None` for `undefined`.
    pub fn project(&mut self, node: &Node, depth: usize) -> Option<Value> {
        match node {
            Node::Undefined => None,
            Node::Leaf(Value::String(text)) => Some(self.text(text)),
            Node::Leaf(leaf) => Some(leaf.clone()),
            _ if depth >= self.limits.max_depth => {
                self.hidden_items += 1;
                Some(NESTED_OMITTED.into())
            }
            Node::Array(values) => {
                let available = self.limits.max_entries.saturating_sub(self.entries);
                let selected = values.len().min(self.limits.max_items).min(available);
                self.entries += selected;
                self.hidden_items += values.len() - selected;
                Some(
                    values[..selected]
                        .iter()
                        .map(|value| self.project(value, depth + 1).unwrap_or(Value::Null))
                        .collect(),
                )
            }
            Node::Object(fields) => Some(self.object(fields, depth)),
        }
    }

    fn text(&mut self, text: &str) -> Value {
        if CREDENTIAL_URL.find(text).is_some() {
            self.hidden_chars += utf16::len(text);
            return "[Credential-bearing URL omitted; open details.]".into();
        }
        let remaining = self.limits.max_text_bytes.saturating_sub(self.text_bytes);
        let projected = &text[..text.floor_char_boundary(remaining)];
        self.text_bytes += projected.len();
        self.hidden_chars += utf16::len(text) - utf16::len(projected);
        projected.into()
    }

    fn object(&mut self, fields: &[(String, Node)], depth: usize) -> Value {
        let field = |name: &str| {
            fields
                .iter()
                .find(|(key, _)| key == name)
                .and_then(|(_, node)| match node {
                    Node::Leaf(value) => Some(value.clone()),
                    _ => None,
                })
        };
        if field("type").is_some_and(|kind| kind == "image") {
            return image_placeholder(field);
        }
        let mut output = Map::new();
        for (key, nested) in fields {
            if self.entries >= self.limits.max_entries
                || output.len() >= self.limits.max_items
                || SECRET_LIKE_KEY.find(key).is_some()
                || utf16::len(key) > 128
            {
                self.hidden_items += 1;
                continue;
            }
            if let Some(projected) = self.project(nested, depth + 1) {
                self.entries += 1;
                output.insert(key.clone(), projected);
            }
        }
        Value::Object(output)
    }
}
