//! The walk over a value. `None` stands for JavaScript's `undefined`.

use serde_json::{Map, Value, json};

use super::rules::{self, number_value};
use super::{Issue, Issues, Literal, Object, Rule, Shape, Unknown};

struct Parsed {
    value: Value,
    issues: Vec<Issue>,
}

pub(super) fn parse(shape: &Shape, value: &Value) -> Result<Value, Issues> {
    let parsed = walk(shape, Some(value), &[]);
    if parsed.issues.is_empty() {
        Ok(parsed.value)
    } else {
        Err(Issues(parsed.issues))
    }
}

fn received(value: Option<&Value>) -> &'static str {
    match value {
        None => "undefined",
        Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
    }
}

fn wrong_type(expected: &str, value: Option<&Value>) -> Issue {
    let message = format!(
        "Invalid input: expected {expected}, received {}",
        received(value)
    );
    Issue::new(
        json!({ "expected": expected, "code": "invalid_type" }),
        message,
    )
}

fn preprocess(rules: &[Rule], value: Option<&Value>) -> Option<Value> {
    let mut read = None;
    for rule in rules {
        if let (Rule::Preprocess(run), Some(value)) = (rule, value) {
            run(read.get_or_insert_with(|| value.clone()));
        }
    }
    read
}

/// Whether the leading size checks bound an array below `length`.
fn over_cap(rules: &[Rule], length: usize) -> bool {
    rules
        .iter()
        .map_while(|rule| match *rule {
            Rule::MinLen(_) => Some(None),
            Rule::MaxLen(max) | Rule::ExactLen(max) => Some(Some(max)),
            _ => None,
        })
        .flatten()
        .any(|max| length as u64 > max)
}

/// `Number(value)` or `Boolean(value)`, for the values JSON can hold.
fn coerce(shape: &Shape, value: Option<&Value>) -> Option<Value> {
    let value = value?;
    match shape {
        Shape::Bool => Some(Value::Bool(match value {
            Value::Null => false,
            Value::Bool(flag) => *flag,
            Value::Number(number) => number.as_f64() != Some(0.0),
            Value::String(text) => !text.is_empty(),
            Value::Array(_) | Value::Object(_) => true,
        })),
        Shape::Number => match value {
            Value::Null => Some(json!(0)),
            Value::Bool(flag) => Some(json!(u8::from(*flag))),
            Value::String(text) => {
                let number = nerve_compat::number::parse_number(text);
                number.is_finite().then(|| number_value(number))
            }
            _ => None,
        },
        _ => None,
    }
}

fn invalid_value(values: Vec<Value>) -> Issue {
    // `stringifyPrimitive` quotes a string without escaping it.
    let shown: Vec<String> = values
        .iter()
        .map(|value| match value {
            Value::String(text) => format!("\"{text}\""),
            other => other.to_string(),
        })
        .collect();
    let message = match shown.as_slice() {
        [only] => format!("Invalid input: expected {only}"),
        all => format!("Invalid option: expected one of {}", all.join("|")),
    };
    Issue::new(
        json!({ "code": "invalid_value", "values": values }),
        message,
    )
}

fn tuple_size(code: &str, key: &str, word: &str, sign: &str) -> Issue {
    let detail = json!({ "code": code, key: 2, "inclusive": true, "origin": "array" });
    Issue::new(
        detail,
        format!("{word}: expected array to have {sign}2 items"),
    )
}

fn prefix(issues: Vec<Issue>, key: &Value, into: &mut Vec<Issue>) {
    for mut issue in issues {
        issue.path.insert(0, key.clone());
        into.push(issue);
    }
}

fn each(rules: &[Rule]) -> &[Rule] {
    rules
        .iter()
        .find_map(|rule| match rule {
            Rule::Each(inner) => Some(*inner),
            _ => None,
        })
        .unwrap_or(&[])
}

/// A record key, or `invalid_key` for one its schema refuses.
fn read_key(key: &str, rules: &[Rule], issues: &mut Vec<Issue>) -> Option<String> {
    let keys = rules.iter().find_map(|rule| match rule {
        Rule::Keys(inner) => Some(*inner),
        _ => None,
    });
    let Some(keys) = keys else {
        return Some(key.to_owned());
    };
    let mut value = Value::String(key.to_owned());
    let mut refused = Vec::new();
    rules::apply(keys, &mut value, &mut refused);
    if refused.is_empty() {
        return value.as_str().map(str::to_owned);
    }
    let refused = serde_json::to_value(&refused).unwrap_or_default();
    let mut issue = Issue::new(
        json!({ "code": "invalid_key", "origin": "record", "issues": refused }),
        "Invalid key in record",
    );
    issue.path = vec![json!(key)];
    issues.push(issue);
    None
}

/// Whether the key schema among a record's rules accepts `key`.
pub(crate) fn key_accepted(rules: &[Rule], key: &str) -> bool {
    read_key(key, rules, &mut Vec::new()).is_some()
}

fn walk(shape: &Shape, value: Option<&Value>, rules: &[Rule]) -> Parsed {
    // Wrappers hand the rules on to the value inside.
    match shape {
        Shape::Nullable(inner) => {
            return if matches!(value, Some(Value::Null)) {
                Parsed {
                    value: Value::Null,
                    issues: Vec::new(),
                }
            } else {
                walk(inner(), value, rules)
            };
        }
        Shape::Ruled(own, inner) => {
            let mut parsed = walk(inner(), value, own);
            rules::apply(rules, &mut parsed.value, &mut parsed.issues);
            return parsed;
        }
        _ => {}
    }
    let coerced = rules
        .iter()
        .any(|rule| matches!(rule, Rule::Coerce))
        .then(|| coerce(shape, value))
        .flatten();
    let value = coerced.as_ref().or(value);
    let preprocessed = preprocess(rules, value);
    let value = preprocessed.as_ref().or(value);
    let mut issues = Vec::new();
    let mut out = value.cloned().unwrap_or(Value::Null);
    match shape {
        Shape::Nullable(_) | Shape::Ruled(..) => unreachable!("handled above"),
        Shape::Any => {}
        Shape::String => {
            if !matches!(value, Some(Value::String(_))) {
                issues.push(wrong_type("string", value));
            }
        }
        Shape::Number => match value {
            Some(Value::Number(number)) => {
                if let Some(number) = number.as_f64().filter(|_| number.is_f64()) {
                    out = number_value(number);
                }
            }
            _ => issues.push(wrong_type("number", value)),
        },
        Shape::Bool => {
            if !matches!(value, Some(Value::Bool(_))) {
                issues.push(wrong_type("boolean", value));
            }
        }
        Shape::Never => issues.push(wrong_type("never", value)),
        Shape::Null => {
            if !matches!(value, Some(Value::Null)) {
                issues.push(wrong_type("null", value));
            }
        }
        Shape::Literal(literal) => {
            let expected = match *literal {
                Literal::Bool(expected) => json!(expected),
                Literal::Int(expected) => json!(expected),
            };
            let holds = match (literal, value) {
                (Literal::Bool(expected), Some(Value::Bool(found))) => expected == found,
                (Literal::Int(expected), Some(Value::Number(found))) => {
                    found.as_f64() == Some(*expected as f64)
                }
                _ => false,
            };
            if holds {
                out = expected;
            } else {
                issues.push(invalid_value(vec![expected]));
            }
        }
        Shape::Enum(values) => {
            if !value
                .and_then(Value::as_str)
                .is_some_and(|text| values.contains(&text))
            {
                issues.push(invalid_value(values.iter().map(|v| json!(v)).collect()));
            }
        }
        Shape::Array(item) => match value {
            // An oversized array fails before any item is read.
            Some(Value::Array(items)) if over_cap(rules, items.len()) => {
                rules::apply(rules, &mut out, &mut issues);
                issues.truncate(1);
                issues.iter_mut().for_each(|issue| issue.continues = false);
                return Parsed { value: out, issues };
            }
            Some(Value::Array(items)) => {
                let mut read = Vec::with_capacity(items.len());
                for (index, entry) in items.iter().enumerate() {
                    let parsed = walk(item(), Some(entry), each(rules));
                    prefix(parsed.issues, &json!(index), &mut issues);
                    read.push(parsed.value);
                }
                out = Value::Array(read);
            }
            _ => issues.push(wrong_type("array", value)),
        },
        Shape::Tuple(first, second) => match value {
            Some(Value::Array(items)) => {
                if items.len() > 2 {
                    issues.push(tuple_size("too_big", "maximum", "Too big", "<="));
                } else if items.len() < 2 {
                    issues.push(tuple_size("too_small", "minimum", "Too small", ">="));
                } else {
                    let mut read = Vec::with_capacity(2);
                    for (index, (item, entry)) in [first, second].into_iter().zip(items).enumerate()
                    {
                        let parsed = walk(item(), Some(entry), rules);
                        prefix(parsed.issues, &json!(index), &mut issues);
                        read.push(parsed.value);
                    }
                    out = Value::Array(read);
                }
            }
            _ => issues.push(wrong_type("tuple", value)),
        },
        Shape::Record(item) => match value {
            Some(Value::Object(map)) => {
                let mut read = Map::new();
                for (key, entry) in map {
                    if key == "__proto__" {
                        continue;
                    }
                    let Some(key) = read_key(key, rules, &mut issues) else {
                        continue;
                    };
                    let parsed = walk(item(), Some(entry), each(rules));
                    prefix(parsed.issues, &json!(key), &mut issues);
                    read.insert(key, parsed.value);
                }
                out = Value::Object(read);
            }
            _ => issues.push(wrong_type("record", value)),
        },
        Shape::Object(object) => match value {
            Some(Value::Object(map)) => {
                out = Value::Object(read_object(object, map, None, &mut issues));
                rules::apply(object.rules, &mut out, &mut issues);
            }
            _ => {
                issues.push(wrong_type("object", value));
                // An intersection refuses once per side.
                for inner in object.flattened {
                    issues.push(match inner() {
                        Shape::Tagged { .. } => not_an_object(value),
                        _ => wrong_type("object", value),
                    });
                }
            }
        },
        Shape::Discriminated { tag, variants } => match value {
            Some(Value::Object(map)) => {
                let found = map.get(*tag);
                let chosen: Vec<_> = variants
                    .iter()
                    .filter(|variant| accepts_tag(variant(), tag, found))
                    .collect();
                if let [only] = chosen.as_slice() {
                    let parsed = walk(only(), value, &[]);
                    out = parsed.value;
                    issues = parsed.issues;
                } else if chosen.is_empty() {
                    let mut options: Vec<Value> = Vec::new();
                    for value in variants.iter().flat_map(|variant| tags(variant(), tag)) {
                        if !options.contains(&value) {
                            options.push(value);
                        }
                    }
                    issues.push(no_discriminator(tag, &options));
                } else {
                    let union: Vec<_> = chosen.iter().map(|v| (&[] as &[Rule], **v)).collect();
                    let parsed = first_of(&union, value);
                    out = parsed.value;
                    issues = parsed.issues;
                }
            }
            _ => issues.push(not_an_object(value)),
        },
        Shape::Tagged { tag, variants } => match value {
            Some(Value::Object(map)) => {
                let found = map.get(*tag).and_then(Value::as_str);
                match variants.iter().find(|(name, _)| Some(*name) == found) {
                    Some((name, inner)) => {
                        let Shape::Object(object) = inner() else {
                            let parsed = walk(inner(), value, &[]);
                            return Parsed {
                                value: parsed.value,
                                issues: parsed.issues,
                            };
                        };
                        out =
                            Value::Object(read_object(object, map, Some((tag, name)), &mut issues));
                        rules::apply(object.rules, &mut out, &mut issues);
                    }
                    None => {
                        let options: Vec<Value> =
                            variants.iter().map(|(name, _)| json!(name)).collect();
                        issues.push(no_discriminator(tag, &options));
                    }
                }
            }
            _ => issues.push(not_an_object(value)),
        },
        Shape::Plain { tag, variants } => {
            let results = variants
                .iter()
                .map(|(name, inner)| match (inner(), value) {
                    (Shape::Object(object), Some(Value::Object(map))) => {
                        let mut issues = Vec::new();
                        if map.get(*tag).and_then(Value::as_str) != Some(name) {
                            issues.push(invalid_value(vec![json!(name)]));
                            issues[0].path.push(json!(tag));
                            issues[0].continues = false;
                        }
                        let mut read = Value::Object(read_object(
                            object,
                            map,
                            Some((tag, name)),
                            &mut issues,
                        ));
                        rules::apply(object.rules, &mut read, &mut issues);
                        Parsed {
                            value: read,
                            issues,
                        }
                    }
                    (shape, value) => walk(shape, value, &[]),
                })
                .collect();
            let parsed = first_success(results, value);
            out = parsed.value;
            issues = parsed.issues;
        }
        Shape::Union(variants) => {
            let parsed = first_of(variants, value);
            out = parsed.value;
            issues = parsed.issues;
        }
    }
    rules::apply(rules, &mut out, &mut issues);
    Parsed { value: out, issues }
}

/// The first variant without issues; else the only one that did not abort.
fn first_of(variants: &[(&[Rule], super::ShapeRef)], value: Option<&Value>) -> Parsed {
    let results = variants
        .iter()
        .map(|(own, inner)| walk(inner(), value, own))
        .collect();
    first_success(results, value)
}

fn first_success(mut results: Vec<Parsed>, value: Option<&Value>) -> Parsed {
    if let Some(index) = results.iter().position(|parsed| parsed.issues.is_empty()) {
        return results.swap_remove(index);
    }
    let open = |parsed: &Parsed| parsed.issues.iter().all(|issue| issue.continues);
    if results.iter().filter(|r| open(r)).count() == 1 {
        results.retain(|r| open(r));
    }
    if results.len() == 1 {
        return results.remove(0);
    }
    let errors: Vec<Value> = results
        .iter()
        .map(|r| serde_json::to_value(&r.issues).unwrap_or_default())
        .collect();
    Parsed {
        value: value.cloned().unwrap_or(Value::Null),
        issues: vec![Issue::new(
            json!({ "code": "invalid_union", "errors": errors }),
            "Invalid input",
        )],
    }
}

/// The values `tag` may have in an object shape or a union of them.
fn tags(shape: &Shape, tag: &str) -> Vec<Value> {
    match shape {
        Shape::Object(object) => match object.fields.iter().find(|field| field.name == tag) {
            Some(field) => match (field.shape)() {
                Shape::Enum(values) => values.iter().map(|value| json!(value)).collect(),
                Shape::Literal(Literal::Bool(flag)) => vec![json!(flag)],
                Shape::Literal(Literal::Int(number)) => vec![json!(number)],
                _ => Vec::new(),
            },
            None => Vec::new(),
        },
        Shape::Discriminated { variants, .. } => variants
            .iter()
            .flat_map(|variant| tags(variant(), tag))
            .collect(),
        Shape::Tagged { tag: own, variants } => {
            if *own == tag {
                variants.iter().map(|(name, _)| json!(name)).collect()
            } else {
                variants
                    .iter()
                    .flat_map(|(_, variant)| tags(variant(), tag))
                    .collect()
            }
        }
        _ => Vec::new(),
    }
}

fn accepts_tag(shape: &Shape, tag: &str, found: Option<&Value>) -> bool {
    // `1.0` is the tag `1`: JavaScript has one number type.
    found.is_some_and(|found| {
        tags(shape, tag).iter().any(|option| match option.as_f64() {
            Some(number) => found.as_f64() == Some(number),
            None => option == found,
        })
    })
}

fn not_an_object(value: Option<&Value>) -> Issue {
    let message = format!(
        "Invalid input: expected object, received {}",
        received(value)
    );
    Issue::new(
        json!({ "code": "invalid_type", "expected": "object" }),
        message,
    )
}

fn no_discriminator(tag: &str, options: &[Value]) -> Issue {
    let quoted: Vec<String> = options
        .iter()
        .map(|option| match option {
            Value::String(name) => format!("'{name}'"),
            other => format!("'{other}'"),
        })
        .collect();
    let message = format!(
        "Invalid discriminator value. Expected {}",
        quoted.join(" | ")
    );
    let mut issue = Issue::new(
        json!({
            "code": "invalid_union",
            "errors": [],
            "note": "No matching discriminator",
            "discriminator": tag,
            "options": options,
        }),
        message,
    );
    issue.path.push(json!(tag));
    issue
}

/// The names an object and the objects merged into it declare.
fn declares(object: &Object, key: &str) -> bool {
    object.fields.iter().any(|field| field.name == key)
        || object.flattened.iter().any(|inner| match inner() {
            Shape::Object(inner) => declares(inner, key),
            Shape::Tagged { tag, variants } => {
                *tag == key
                    || variants.iter().any(
                        |(_, variant)| matches!(variant(), Shape::Object(v) if declares(v, key)),
                    )
            }
            _ => false,
        })
}

fn normalize_numbers(value: &mut Value) {
    match value {
        Value::Number(number) => {
            if let Some(float) = number.as_f64().filter(|_| number.is_f64()) {
                *value = number_value(float);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(normalize_numbers),
        Value::Object(map) => map.values_mut().for_each(normalize_numbers),
        _ => {}
    }
}

fn read_object(
    object: &Object,
    map: &Map<String, Value>,
    tag: Option<(&str, &str)>,
    issues: &mut Vec<Issue>,
) -> Map<String, Value> {
    let mut out = Map::new();
    for (index, field) in object.fields.iter().map(Some).chain([None]).enumerate() {
        if let Some((tag, name)) = tag
            && (index == object.tag_at || (field.is_none() && object.tag_at > index))
        {
            out.insert(tag.to_owned(), json!(name));
        }
        let Some(field) = field else { break };
        let present = map.get(field.name);
        if present.is_none() {
            if let Some(default) = field.default {
                let mut filled = default();
                normalize_numbers(&mut filled);
                out.insert(field.name.to_owned(), filled);
                continue;
            }
            if field.optional {
                continue;
            }
        }
        let parsed = walk((field.shape)(), present, field.rules);
        let key = json!(field.name);
        if present.is_none() && parsed.issues.is_empty() {
            let mut issue = Issue::new(
                json!({ "code": "invalid_type", "expected": "nonoptional" }),
                "Invalid input: expected nonoptional, received undefined",
            );
            issue.path.push(key.clone());
            issues.push(issue);
        }
        prefix(parsed.issues, &key, issues);
        if present.is_some() {
            out.insert(field.name.to_owned(), parsed.value);
        }
    }
    for inner in object.flattened {
        let parsed = walk(inner(), Some(&Value::Object(map.clone())), &[]);
        issues.extend(parsed.issues);
        if let Value::Object(read) = parsed.value {
            out.extend(read);
        }
    }
    let unknown: Vec<&String> = map
        .keys()
        .filter(|key| !declares(object, key) && tag.is_none_or(|(tag, _)| tag != key.as_str()))
        .collect();
    match object.unknown {
        Unknown::Strip => {}
        Unknown::Keep => {
            for key in unknown {
                if key != "__proto__" {
                    out.insert(key.clone(), map[key.as_str()].clone());
                }
            }
        }
        Unknown::Refuse if unknown.is_empty() => {}
        Unknown::Refuse => {
            let quoted: Vec<String> = unknown.iter().map(|k| json!(k).to_string()).collect();
            let plural = if unknown.len() > 1 { "s" } else { "" };
            let message = format!("Unrecognized key{plural}: {}", quoted.join(", "));
            issues.push(
                Issue::new(
                    json!({ "code": "unrecognized_keys", "keys": unknown }),
                    message,
                )
                .continuing(),
            );
        }
    }
    out
}
