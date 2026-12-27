//! What the scan can read from a call's argument tokens.

use super::tokenizer::{Token, TokenKind};
use serde_json::{Map, Value};

const TARGET_KEYS: [&str; 4] = ["id", "key", "space", "project"];

fn opens(token: &Token) -> bool {
    token.kind == TokenKind::Punct && matches!(token.text.as_str(), "(" | "[" | "{" | "${")
}

fn closes(token: &Token) -> bool {
    token.kind == TokenKind::Punct && matches!(token.text.as_str(), ")" | "]" | "}")
}

/// Top-level arguments of the call whose `(` is at `open`.
pub(super) fn call_arguments(tokens: &[Token], open: usize) -> Vec<Vec<Token>> {
    let mut args: Vec<Vec<Token>> = Vec::new();
    let mut depth = 0i32;
    for token in &tokens[open..] {
        if opens(token) {
            depth += 1;
            if depth == 1 {
                continue;
            }
        } else if closes(token) {
            depth -= 1;
            if depth == 0 {
                return args;
            }
        } else if token.is_punct(",") && depth == 1 {
            args.push(Vec::new());
            continue;
        }
        if depth >= 1 {
            if args.is_empty() {
                args.push(Vec::new());
            }
            if let Some(last) = args.last_mut() {
                last.push(token.clone());
            }
        }
    }
    args
}

/// Literal identifiers of the call: a string first argument or `{ id: "…" }` values.
pub(super) fn call_targets(args: &[Vec<Token>]) -> Vec<String> {
    let Some(first) = args.first() else {
        return Vec::new();
    };
    if let [only] = first.as_slice()
        && only.kind == TokenKind::Str
    {
        return vec![only.text.clone()];
    }
    let mut targets = Vec::new();
    let mut depth = 0i32;
    for (i, token) in first.iter().enumerate() {
        if token.kind == TokenKind::Punct {
            if opens(token) {
                depth += 1;
            } else if closes(token) {
                depth -= 1;
            }
        } else if depth == 1
            && token.kind == TokenKind::Id
            && TARGET_KEYS.contains(&token.text.as_str())
            && first.get(i + 1).is_some_and(|t| t.text == ":")
            && let Some(value) = first.get(i + 2)
            && matches!(value.kind, TokenKind::Str | TokenKind::Num)
        {
            targets.push(value.text.clone());
        }
    }
    targets
}

struct Property<'a> {
    /// Absent when computed, spread or otherwise not a plain key.
    key: Option<&'a str>,
    value: &'a [Token],
}

/// Top-level properties of an object literal.
fn object_properties(options: &[Token]) -> Option<Vec<Property<'_>>> {
    let [first, .., last] = options else {
        return None;
    };
    if first.text != "{" || last.text != "}" {
        return None;
    }
    let inner = &options[1..options.len() - 1];
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut from = 0;
    for (i, token) in inner.iter().enumerate() {
        if opens(token) {
            depth += 1;
        } else if closes(token) {
            depth -= 1;
        } else if token.is_punct(",") && depth == 0 {
            parts.push(&inner[from..i]);
            from = i + 1;
        }
    }
    parts.push(&inner[from..]);
    let property = |part: &'_ [Token]| -> Option<(bool, bool)> {
        let key = part.first()?;
        let plain = matches!(key.kind, TokenKind::Id | TokenKind::Str);
        let pair = plain && part.get(1).is_some_and(|t| t.text == ":");
        let shorthand = key.kind == TokenKind::Id && part.len() == 1;
        Some((pair, shorthand))
    };
    Some(
        parts
            .into_iter()
            .filter_map(|part| {
                let (pair, shorthand) = property(part)?;
                let key = (pair || shorthand).then(|| part[0].text.as_str());
                let value = if pair { &part[2..] } else { part };
                Some(Property { key, value })
            })
            .collect(),
    )
}

/// `Number(text)` of a decimal literal, printed as `JSON.stringify` prints it.
fn number(text: &str) -> Option<Value> {
    let decimal = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let valid = match text.split_once('.') {
        Some((whole, fraction)) => decimal(whole) && decimal(fraction),
        None => decimal(text),
    };
    if !valid {
        return None;
    }
    let value: f64 = text.parse().ok()?;
    const SAFE: f64 = 9_007_199_254_740_992.0;
    if value.fract() == 0.0 && value < SAFE {
        return Some(Value::from(value as u64));
    }
    Some(serde_json::Number::from_f64(value).map_or(Value::Null, Value::Number))
}

struct Parser<'a> {
    tokens: &'a [Token],
    at: usize,
    depth: usize,
}

impl Parser<'_> {
    fn text(&self, offset: usize) -> Option<&str> {
        self.tokens.get(self.at + offset).map(|t| t.text.as_str())
    }

    /// After an item: `,` or the closer.
    fn separator(&mut self, closer: &str) -> Option<()> {
        match self.text(0) {
            Some(",") => {
                self.at += 1;
                Some(())
            }
            Some(text) if text == closer => Some(()),
            _ => None,
        }
    }

    fn value(&mut self) -> Option<Value> {
        let token = self.tokens.get(self.at)?;
        match token.kind {
            TokenKind::Str => {
                self.at += 1;
                Some(Value::String(token.text.clone()))
            }
            TokenKind::Num => {
                let value = number(&token.text)?;
                self.at += 1;
                Some(value)
            }
            TokenKind::Id => {
                let value = match token.text.as_str() {
                    "true" => Value::Bool(true),
                    "false" => Value::Bool(false),
                    "null" => Value::Null,
                    _ => return None,
                };
                self.at += 1;
                Some(value)
            }
            TokenKind::Punct if token.text == "[" || token.text == "{" => {
                // Deeper than any real argument; the recursion must not overflow.
                if self.depth == 64 {
                    return None;
                }
                self.depth += 1;
                self.at += 1;
                let value = if token.text == "[" {
                    self.array()
                } else {
                    self.object()
                };
                self.depth -= 1;
                value
            }
            _ => None,
        }
    }

    fn array(&mut self) -> Option<Value> {
        let mut items = Vec::new();
        while self.text(0) != Some("]") {
            items.push(self.value()?);
            self.separator("]")?;
        }
        self.at += 1;
        Some(Value::Array(items))
    }

    fn object(&mut self) -> Option<Value> {
        let mut object = Map::new();
        while self.text(0) != Some("}") {
            let key = self.tokens.get(self.at)?;
            if !matches!(key.kind, TokenKind::Id | TokenKind::Str)
                || self.text(1) != Some(":")
                || key.text == "__proto__"
            {
                return None;
            }
            self.at += 2;
            let value = self.value()?;
            object.insert(key.text.clone(), value);
            self.separator("}")?;
        }
        self.at += 1;
        Some(Value::Object(object))
    }
}

/// The value of a literal expression (strings, numbers, booleans, null, arrays and
/// plain objects of those); `None` when it is not literal.
pub(super) fn literal_value(tokens: &[Token]) -> Option<Value> {
    let mut parser = Parser {
        tokens,
        at: 0,
        depth: 0,
    };
    let value = parser.value()?;
    (parser.at == tokens.len()).then_some(value)
}

/// The argument of a method with scan options: the literal values of those options from
/// an object literal, with every other option present as `null`.
pub(super) fn scan_options_value(args: &[Vec<Token>], keys: &[String]) -> Option<Value> {
    let [only] = args else {
        return None;
    };
    let mut value = Map::new();
    for property in object_properties(only)? {
        let key = property.key?;
        let entry = if keys.iter().any(|k| k == key) {
            literal_value(property.value)?
        } else {
            Value::Null
        };
        value.insert(key.to_string(), entry);
    }
    Some(Value::Object(value))
}
