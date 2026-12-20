//! Turns the contracts JSON Schema (exported from the zod contracts by
//! `packages/contracts/scripts/export-native-client-schema.ts`) into Rust
//! types. `nerve-contracts`' build script calls [`generate`]; nothing
//! generated is checked in.

use anyhow::{Context, Result, bail};
use heck::ToUpperCamelCase;
use quote::{format_ident, quote};
use serde_json::Value;
use typify::{TypeSpace, TypeSpaceSettings};

/// Rust source for the schema document `schema` (formatted when `rustfmt`
/// is available). The caller includes it inside a module that allows lints.
pub fn generate(schema: &str) -> Result<String> {
    let mut document: Value = serde_json::from_str(schema).context("parsing the schema")?;
    relax(&mut document);

    let mut definitions = document["definitions"]
        .as_object()
        .context("missing definitions")?
        .clone();
    hoist_variant_properties(&mut definitions);
    let root: schemars::schema::RootSchema = serde_json::from_value(serde_json::json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "definitions": definitions,
    }))?;

    let mut space = TypeSpace::new(&TypeSpaceSettings::default());
    space.add_ref_types(root.definitions)?;
    let types = space.to_stream()?;

    let operations = operation_impls(&document["x-operations"])?;
    let notices = notice_impls(&document["x-notifications"])?;

    let tokens = quote! {
        #types
        #operations
        #notices
    };
    let source = tokens.to_string();
    // Formatting only helps reading the output; it is not required to compile.
    Ok(rustfmt(&source).unwrap_or(source))
}

fn rustfmt(source: &str) -> Result<String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut child = Command::new("rustfmt")
        .args(["--edition", "2024", "--emit", "stdout"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("running rustfmt")?;
    child
        .stdin
        .take()
        .context("rustfmt stdin")?
        .write_all(source.as_bytes())?;
    let output = child.wait_with_output()?;
    if !output.status.success() {
        bail!(
            "rustfmt failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Ok(String::from_utf8(output.stdout)?)
}

/// Drops constraints that would turn plain strings and numbers into validated
/// newtypes, and allows unknown fields so a newer daemon can add fields
/// without breaking this client. The daemon validates its own output.
fn relax(value: &mut Value) {
    match value {
        Value::Object(map) => {
            // Tuples (`items` as a list) keep their length: typify needs it.
            let tuple = map.get("items").is_some_and(Value::is_array);
            for key in [
                "pattern",
                "format",
                "minLength",
                "maxLength",
                "minItems",
                "maxItems",
                "maximum",
                "exclusiveMaximum",
                "propertyNames",
                "maxProperties",
            ] {
                if !(tuple && matches!(key, "minItems" | "maxItems")) {
                    map.remove(key);
                }
            }
            if map.get("additionalProperties") == Some(&Value::Bool(false)) {
                map.remove("additionalProperties");
            }
            for child in map.values_mut() {
                relax(child);
            }
            collapse_string_union(map);
            collapse_symbol_enum(map);
        }
        Value::Array(items) => items.iter_mut().for_each(relax),
        _ => {}
    }
}

/// An enum whose members have no letters or digits (git's status codes
/// `"?"`, `"!"`, `" "`) has no Rust variant names; it is a plain string.
fn collapse_symbol_enum(map: &mut serde_json::Map<String, Value>) {
    let Some(Value::Array(members)) = map.get("enum") else {
        return;
    };
    let symbolic = members.iter().any(|m| {
        m.as_str()
            .is_some_and(|s| !s.chars().any(char::is_alphanumeric))
    });
    if symbolic {
        map.remove("enum");
        map.insert("type".into(), Value::String("string".into()));
    }
}

/// `anyOf: [string, "literal"]` (a pattern-checked string or a sentinel) is
/// just a string once patterns are gone; typify cannot model it otherwise.
fn collapse_string_union(map: &mut serde_json::Map<String, Value>) {
    for key in ["anyOf", "oneOf"] {
        let Some(Value::Array(variants)) = map.get(key) else {
            continue;
        };
        let all_strings = variants
            .iter()
            .all(|v| v.get("type").and_then(Value::as_str) == Some("string"));
        let has_open_string = variants
            .iter()
            .any(|v| v.get("const").is_none() && v.get("enum").is_none());
        if all_strings && has_open_string {
            map.remove(key);
            map.insert("type".into(), Value::String("string".into()));
        }
    }
}

/// typify names an inline property schema `<Parent><Property>` without the
/// variant, so in a tagged union every variant's `payload` would collide and
/// silently share the first variant's type. Hoist each variant's inline
/// object/union properties into their own definitions named
/// `<Parent><Variant><Property>`, recursively.
fn hoist_variant_properties(definitions: &mut serde_json::Map<String, Value>) {
    let mut queue: Vec<String> = definitions.keys().cloned().collect();
    while let Some(name) = queue.pop() {
        let Some(schema) = definitions.get_mut(&name) else {
            continue;
        };
        let mut hoisted = Vec::new();
        hoist_in(schema, &name, &mut hoisted);
        for (new_name, new_schema) in hoisted {
            definitions.insert(new_name.clone(), new_schema);
            queue.push(new_name);
        }
    }
}

/// Walks `schema` (named `context` by its path) and hoists the inline
/// properties of every tagged-union variant it finds, at any depth.
fn hoist_in(schema: &mut Value, context: &str, hoisted: &mut Vec<(String, Value)>) {
    for key in ["oneOf", "anyOf"] {
        let Some(Value::Array(variants)) = schema.get_mut(key) else {
            continue;
        };
        let tag_key = discriminator(variants);
        for (index, variant) in variants.iter_mut().enumerate() {
            if variant.get("properties").is_none() {
                // A member that is itself a union (or `null`): nest its names
                // under the member's index so they cannot collide with ours.
                hoist_in(variant, &format!("{context}Variant{index}"), hoisted);
                continue;
            }
            let tag = tag_key
                .as_ref()
                .and_then(|k| {
                    variant["properties"][k.as_str()]["const"]
                        .as_str()
                        .map(str::to_string)
                })
                .unwrap_or_else(|| format!("variant{index}"));
            let variant_context = format!("{context}{}", tag.to_upper_camel_case());
            let Some(Value::Object(properties)) = variant.get_mut("properties") else {
                continue;
            };
            for (property, child) in properties.iter_mut() {
                if Some(property) == tag_key.as_ref() {
                    continue;
                }
                let name = format!("{variant_context}{}", property.to_upper_camel_case());
                // Objects, unions and string literals all get a name from typify.
                let inline = child.get("$ref").is_none()
                    && ["properties", "oneOf", "anyOf", "enum", "const"]
                        .iter()
                        .any(|k| child.get(*k).is_some());
                if let Some(member) = nullable_member(child).filter(|_| inline) {
                    // `T | null`: hoist T and keep the null alternative here,
                    // or typify names the option and its object alike.
                    let schema = std::mem::replace(
                        member,
                        serde_json::json!({ "$ref": format!("#/definitions/{name}") }),
                    );
                    hoisted.push((name, schema));
                } else if inline {
                    let schema = std::mem::replace(
                        child,
                        serde_json::json!({ "$ref": format!("#/definitions/{name}") }),
                    );
                    hoisted.push((name, schema));
                } else {
                    hoist_in(child, &name, hoisted);
                }
            }
        }
    }
    if let Some(Value::Object(properties)) = schema.get_mut("properties") {
        for (property, child) in properties.iter_mut() {
            hoist_in(
                child,
                &format!("{context}{}", property.to_upper_camel_case()),
                hoisted,
            );
        }
    }
    if let Some(items) = schema.get_mut("items") {
        hoist_in(items, &format!("{context}Item"), hoisted);
    }
}

/// The non-null member of an inline `anyOf: [T, {type: null}]` whose T is an
/// object or union.
fn nullable_member(schema: &mut Value) -> Option<&mut Value> {
    let Some(Value::Array(members)) = schema.get_mut("anyOf") else {
        return None;
    };
    if members.len() != 2 {
        return None;
    }
    let null_at = members
        .iter()
        .position(|m| m.get("type") == Some(&Value::String("null".into())))?;
    let member = &mut members[1 - null_at];
    let named = member.get("$ref").is_none()
        && ["properties", "oneOf", "anyOf"]
            .iter()
            .any(|k| member.get(*k).is_some());
    named.then_some(member)
}

/// The property that is a distinct string `const` in every variant: the union's tag.
fn discriminator(variants: &[Value]) -> Option<String> {
    let first = variants.first()?.get("properties")?.as_object()?;
    first
        .keys()
        .find(|key| {
            let tags: Vec<&str> = variants
                .iter()
                .filter_map(|v| v["properties"][key.as_str()]["const"].as_str())
                .collect();
            let unique: std::collections::HashSet<&&str> = tags.iter().collect();
            tags.len() == variants.len() && unique.len() == tags.len()
        })
        .cloned()
}

fn operation_impls(table: &Value) -> Result<proc_macro2::TokenStream> {
    let mut items = Vec::new();
    let methods: Vec<&String> = table
        .as_object()
        .context("missing x-operations")?
        .keys()
        .collect();
    items.push(quote! {
        /// Every operation this client calls; advertised as `operation.<method>` capabilities.
        pub const OPERATION_METHODS: &[&str] = &[#(#methods),*];
    });
    for (method, entry) in table.as_object().context("missing x-operations")? {
        let marker = format_ident!("{}", method.replace('.', "_").to_upper_camel_case());
        let params = format_ident!("{}", str_field(entry, "params")?);
        let result = format_ident!("{}", str_field(entry, "result")?);
        let doc = format!("The `{method}` operation.");
        // Operations sharing a schema share its type; alias it per operation.
        for (suffix, target) in [("Params", &params), ("Result", &result)] {
            let alias = format_ident!("{}{suffix}", marker);
            if alias != *target {
                items.push(quote! { pub type #alias = #target; });
            }
        }
        items.push(quote! {
            #[doc = #doc]
            pub struct #marker;
            impl crate::Operation for #marker {
                const METHOD: &'static str = #method;
                type Params = #params;
                type Result = #result;
            }
        });
    }
    Ok(quote! { pub mod operations { use super::*; #(#items)* } pub use operations::*; })
}

fn notice_impls(table: &Value) -> Result<proc_macro2::TokenStream> {
    let mut items = Vec::new();
    for (event_type, name) in table.as_object().context("missing x-notifications")? {
        let ty = format_ident!("{}", name.as_str().context("notice name")?);
        items.push(quote! {
            impl crate::Notice for #ty {
                const TYPE: &'static str = #event_type;
            }
        });
    }
    Ok(quote! { #(#items)* })
}

fn str_field<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .with_context(|| format!("missing {key}"))
}
