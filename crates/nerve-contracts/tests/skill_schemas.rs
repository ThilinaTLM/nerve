//! The JSON Schemas the `configure-nerve` skill gives the model, against the
//! types that read those files. A schema is edited by hand; this fails when it
//! and its type differ.
//!
//! Compared: properties, which are required, whether others are refused, types,
//! enum and literal values, and length, size, range and pattern limits. Checks
//! written in code (`check = ..`) and descriptions are not compared.

use std::collections::{BTreeMap, BTreeSet};

use nerve_contracts::shape::{Literal, Object, Rule, Shape, ShapeRef, Unknown};
use nerve_contracts::{
    AgentPreferences, Contract, LaunchDefinitionFile, PermissionOverlayDocument, PermissionRuleSet,
    ProfileDefinition,
};
use serde_json::Value;

#[test]
fn skill_schemas_match_their_types() {
    let mut errors = Vec::new();
    check::<ProfileDefinition>("agent-profile", &mut errors);
    check::<AgentPreferences>("agent-preferences", &mut errors);
    check::<PermissionRuleSet>("permission-rule-set", &mut errors);
    check::<PermissionOverlayDocument>("permission-overlays", &mut errors);
    check::<LaunchDefinitionFile>("launch-definitions", &mut errors);
    assert!(
        errors.is_empty(),
        "edit assets/skills/configure-nerve/reference/schemas to match the types:\n{}",
        errors.join("\n")
    );
}

fn check<T: Contract>(name: &str, errors: &mut Vec<String>) {
    let path = format!(
        "{}/../../assets/skills/configure-nerve/reference/schemas/{name}.schema.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let root: Value = serde_json::from_str(&text).unwrap();
    Walk { root: &root }.node(T::shape(), &[], &root, name, errors);
}

struct Walk<'a> {
    root: &'a Value,
}

impl<'a> Walk<'a> {
    /// The schema with its `$ref`s followed; keys beside a `$ref` count too.
    fn resolve(&self, node: &Value) -> Value {
        let Some(reference) = node.get("$ref").and_then(Value::as_str) else {
            return node.clone();
        };
        let target = self
            .root
            .pointer(reference.trim_start_matches('#'))
            .unwrap_or_else(|| panic!("no {reference}"));
        let mut merged = self.resolve(target);
        for (key, value) in node.as_object().into_iter().flatten() {
            if key != "$ref" {
                merged[key] = value.clone();
            }
        }
        merged
    }

    fn node(
        &self,
        shape: &Shape,
        rules: &[Rule],
        node: &Value,
        at: &str,
        errors: &mut Vec<String>,
    ) {
        let node = self.resolve(node);
        match shape {
            Shape::Ruled(more, inner) => {
                let rules: Vec<Rule> = rules.iter().chain(*more).copied().collect();
                self.node(inner(), &rules, &node, at, errors);
            }
            Shape::Nullable(inner) => {
                let options = options(&node);
                let others: Vec<&&Value> = options
                    .iter()
                    .filter(|option| self.resolve(option)["type"] != "null")
                    .collect();
                if others.len() == options.len() {
                    errors.push(format!("{at}: null is allowed by the type"));
                }
                match others.as_slice() {
                    [one] => self.node(inner(), rules, one, at, errors),
                    _ => errors.push(format!("{at}: expected one schema beside null")),
                }
            }
            Shape::String => {
                expect(&node, "type", &["string"], at, errors);
                limits(rules, &node, ["minLength", "maxLength"], at, errors);
                for rule in rules {
                    let pattern = match rule {
                        Rule::Regex(pattern) | Rule::RegexMessage(pattern, _) => {
                            (*pattern).to_owned()
                        }
                        Rule::StartsWith(prefix) => format!("^{prefix}.*"),
                        _ => continue,
                    };
                    if node["pattern"] != pattern.as_str() {
                        errors.push(format!("{at}: pattern is {pattern}"));
                    }
                }
            }
            Shape::Number => {
                let int = rules.iter().any(|rule| matches!(rule, Rule::Int));
                let kind = if int { "integer" } else { "number" };
                expect(&node, "type", &[kind], at, errors);
                for rule in rules {
                    let (key, limit) = match rule {
                        Rule::Min(n) => ("minimum", *n),
                        Rule::Max(n) => ("maximum", *n),
                        Rule::Gt(n) => ("exclusiveMinimum", *n),
                        Rule::Lt(n) => ("exclusiveMaximum", *n),
                        _ => continue,
                    };
                    if node[key].as_f64() != Some(limit) {
                        errors.push(format!("{at}: {key} is {limit}"));
                    }
                }
            }
            Shape::Bool => expect(&node, "type", &["boolean"], at, errors),
            Shape::Null => expect(&node, "type", &["null"], at, errors),
            Shape::Any | Shape::Never => {}
            Shape::Literal(literal) => {
                let value = match literal {
                    Literal::Bool(value) => Value::from(*value),
                    Literal::Int(value) => Value::from(*value),
                };
                if node["const"] != value {
                    errors.push(format!("{at}: the value is {value}"));
                }
            }
            Shape::Enum(values) => {
                let listed = strings(&node);
                let wanted: BTreeSet<String> = values.iter().map(|v| (*v).to_owned()).collect();
                if listed != wanted {
                    errors.push(format!("{at}: values are {wanted:?}, schema {listed:?}"));
                }
            }
            Shape::Array(item) => {
                expect(&node, "type", &["array"], at, errors);
                limits(rules, &node, ["minItems", "maxItems"], at, errors);
                self.node(
                    item(),
                    each(rules),
                    &node["items"],
                    &format!("{at}[]"),
                    errors,
                );
            }
            Shape::Tuple(..) => errors.push(format!("{at}: tuples are not compared yet")),
            Shape::Record(value) => {
                expect(&node, "type", &["object"], at, errors);
                let schema = &node["additionalProperties"];
                self.node(value(), each(rules), schema, &format!("{at}.*"), errors);
            }
            Shape::Object(object) => self.object(object, &node, at, errors),
            Shape::Tagged { tag, variants } | Shape::Plain { tag, variants } => {
                let shapes: Vec<ShapeRef> = variants.iter().map(|(_, shape)| *shape).collect();
                self.union(Some(tag), &shapes, &node, at, errors);
            }
            Shape::Discriminated { tag, variants } => {
                self.union(Some(tag), variants, &node, at, errors);
            }
            Shape::Union(variants) => {
                let shapes: Vec<ShapeRef> = variants.iter().map(|(_, shape)| *shape).collect();
                self.union(None, &shapes, &node, at, errors);
            }
        }
    }

    fn object(&self, object: &Object, node: &Value, at: &str, errors: &mut Vec<String>) {
        expect(node, "type", &["object"], at, errors);
        let mut fields = BTreeMap::new();
        collect(object, &mut fields);
        let properties = node["properties"].as_object().cloned().unwrap_or_default();
        let listed: BTreeSet<&str> = node["required"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        for name in properties.keys() {
            // The tag of a tagged union is not among the variant's fields.
            if !fields.contains_key(name.as_str()) && properties[name].get("const").is_none() {
                errors.push(format!("{at}.{name}: the type has no such field"));
            }
        }
        for (name, field) in fields {
            let at = format!("{at}.{name}");
            let Some(property) = properties.get(name) else {
                errors.push(format!("{at}: missing in the schema"));
                continue;
            };
            let required = !field.0 && !matches!((field.1)(), Shape::Never);
            if required != listed.contains(name) {
                errors.push(format!("{at}: required is {required}"));
            }
            self.node((field.1)(), field.2, property, &at, errors);
        }
        let refuses = node["additionalProperties"] == false;
        if refuses != (object.unknown == Unknown::Refuse) {
            errors.push(format!("{at}: other properties refused is {}", !refuses));
        }
    }

    /// Variants are matched by their tag value, or by their order.
    fn union(
        &self,
        tag: Option<&str>,
        variants: &[ShapeRef],
        node: &Value,
        at: &str,
        errors: &mut Vec<String>,
    ) {
        let options = options(node);
        if options.len() != variants.len() {
            errors.push(format!(
                "{at}: the type has {} alternatives, the schema {}",
                variants.len(),
                options.len()
            ));
            return;
        }
        for (index, (variant, option)) in variants.iter().zip(options).enumerate() {
            let label = tag
                .map(|tag| self.resolve(option)["properties"][tag]["const"].to_string())
                .unwrap_or_else(|| index.to_string());
            self.node(variant(), &[], option, &format!("{at}<{label}>"), errors);
        }
    }
}

type Fields = BTreeMap<&'static str, (bool, ShapeRef, &'static [Rule])>;

/// The fields of an object and of those merged into it: may be left out, shape
/// and rules.
fn collect(object: &Object, into: &mut Fields) {
    for field in object.fields {
        let optional = field.optional || field.default.is_some();
        into.insert(field.name, (optional, field.shape, field.rules));
    }
    for shape in object.flattened {
        if let Shape::Object(inner) = shape() {
            collect(inner, into);
        }
    }
}

fn options(node: &Value) -> Vec<&Value> {
    node.get("anyOf")
        .or_else(|| node.get("oneOf"))
        .and_then(Value::as_array)
        .map_or_else(|| vec![node], |options| options.iter().collect())
}

fn strings(node: &Value) -> BTreeSet<String> {
    node["enum"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(node.get("const"))
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

fn expect(node: &Value, key: &str, wanted: &[&str], at: &str, errors: &mut Vec<String>) {
    if !wanted.iter().any(|w| node[key] == *w) {
        errors.push(format!("{at}: {key} is {wanted:?}, schema {}", node[key]));
    }
}

fn limits(rules: &[Rule], node: &Value, keys: [&str; 2], at: &str, errors: &mut Vec<String>) {
    for rule in rules {
        let (key, limit) = match rule {
            Rule::MinLen(n) => (keys[0], *n),
            Rule::MaxLen(n) => (keys[1], *n),
            _ => continue,
        };
        if node[key].as_u64() != Some(limit) {
            errors.push(format!("{at}: {key} is {limit}"));
        }
    }
}

/// The rules of every item or value.
fn each(rules: &[Rule]) -> &'static [Rule] {
    rules
        .iter()
        .find_map(|rule| match rule {
            Rule::Each(rules) => Some(*rules),
            _ => None,
        })
        .unwrap_or(&[])
}
