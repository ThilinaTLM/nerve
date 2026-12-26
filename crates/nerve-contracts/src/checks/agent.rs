//! Checks of agent configuration and profiles.

use std::collections::HashSet;

use serde_json::{Map, Value, json};

use super::{filled, text};
use crate::shape::{Contract, Refine, Shape, key_accepted};
use crate::{ChildSettingsOverrides, LeadSettingsOverrides};

const INSTRUCTIONS_MAX_BYTES: usize = 16_384;

fn is_empty_object(value: &Value) -> bool {
    value.as_object().is_some_and(Map::is_empty)
}

pub(crate) fn nonempty(value: &mut Value, refine: &mut Refine) {
    if is_empty_object(value) {
        refine.refine("Invalid input");
    }
}

pub(crate) fn tool_entry(value: &mut Value, refine: &mut Refine) {
    if is_empty_object(value) {
        refine.refine("Empty tool entry");
    }
}

pub(crate) fn instructions(value: &mut Value, refine: &mut Refine) {
    if value
        .as_str()
        .is_some_and(|text| text.len() > INSTRUCTIONS_MAX_BYTES)
    {
        refine.refine(&format!(
            "Instructions must be at most {INSTRUCTIONS_MAX_BYTES} bytes"
        ));
    }
}

pub(crate) fn field_provenance(value: &mut Value, refine: &mut Refine) {
    let source = text(value, "source");
    if (source == "requirement" || source == "recommendation") && !filled(value, "profile") {
        refine.at_path(
            &[json!("profile")],
            "Profile contributions must identify the controlling profile",
        );
    }
}

pub(crate) fn legacy_repair(value: &mut Value, refine: &mut Refine) {
    if value.get("legacyFile").is_some() && text(&value["scope"], "scope") == "conversation" {
        refine.add("Legacy repair is user/project only");
    }
}

fn entries(value: &Value) -> impl Iterator<Item = (&String, &Value)> {
    value.as_object().into_iter().flatten()
}

/// The leaf settings of a document as JSON pointers: atomic values are leaves
/// even when they are objects.
fn settings_paths(value: &Value) -> Vec<String> {
    fn walk(node: &Value, path: String, out: &mut Vec<String>) {
        let atomic = path == "model"
            || path.ends_with("/model")
            || path == "/tools/bash/settings/autoPromotion";
        match node {
            Value::Object(map) if !atomic => {
                for (key, child) in map {
                    let key = key.replace('~', "~0").replace('/', "~1");
                    walk(child, format!("{path}/{key}"), out);
                }
            }
            _ => out.push(path),
        }
    }
    let mut out = Vec::new();
    if value.is_object() {
        walk(value, String::new(), &mut out);
    }
    out
}

fn within(path: &str, base: &str) -> bool {
    path.strip_prefix(base)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// One path is the other or holds it.
fn nested(a: &str, b: &str) -> bool {
    within(a, b) || within(b, a)
}

fn skill_source(path: &str) -> Option<&str> {
    path.strip_prefix("/skills/defaults/").or_else(|| {
        path.starts_with("/skills/")
            .then(|| path.split('/').nth(2))
            .flatten()
    })
}

fn settings_overlap(x: &str, y: &str) -> bool {
    let mcp = |defaults: &str, server: &str| {
        defaults.starts_with("/mcpServers/defaults") && server.starts_with("/mcpServers/servers/")
    };
    let default = |path: &str| path.starts_with("/skills/defaults/");
    nested(x, y)
        || mcp(x, y)
        || mcp(y, x)
        || (skill_source(x).is_some()
            && skill_source(x) == skill_source(y)
            && (default(x) || default(y)))
}

/// The recommended settings a profile also requires.
fn requirement_overlaps(recommendations: &Value, requirements: &Value) -> Vec<String> {
    let required = settings_paths(requirements);
    let mut paths = settings_paths(recommendations);
    paths.retain(|x| required.iter().any(|y| settings_overlap(x, y)));
    paths
}

fn extension_overlaps(extensions: &Value) -> Vec<String> {
    let mut overlaps = Vec::new();
    for (id, required) in entries(&extensions["requirements"]) {
        let Some(recommended) = extensions["recommendations"].get(id) else {
            continue;
        };
        if recommended.get("enabled").is_some() && required.get("enabled").is_some() {
            overlaps.push(format!("/extensions/{id}/enabled"));
        }
        for (key, _) in entries(&required["settings"]) {
            if recommended["settings"].get(key).is_some() {
                overlaps.push(format!("/extensions/{id}/settings/{key}"));
            }
        }
    }
    overlaps
}

pub(crate) fn profile_overlap(profile: &mut Value, refine: &mut Refine) {
    for pointer in extension_overlaps(&profile["extensions"]) {
        refine.at_path(
            &[json!("extensions"), json!("requirements")],
            &format!("Recommendation/requirement overlap: {pointer}"),
        );
    }
    for pointer in requirement_overlaps(&profile["recommendations"], &profile["requirements"]) {
        refine.at_path(
            &[json!("requirements")],
            &format!("Recommendation/requirement overlap: {pointer}"),
        );
    }
}

fn child_compatible(settings: &Value) -> bool {
    crate::shape::normalize::<ChildSettingsOverrides>(settings).is_ok()
}

pub(crate) fn profile_definition(profile: &mut Value, refine: &mut Refine) {
    profile_overlap(profile, refine);
    if text(profile, "usableBy") == "lead" {
        return;
    }
    for section in ["recommendations", "requirements"] {
        if let Some(settings) = profile.get(section)
            && !child_compatible(settings)
        {
            refine.at_path(&[json!(section)], "Profile must be child-compatible");
        }
    }
}

pub(crate) fn child_conversation(document: &mut Value, refine: &mut Refine) {
    let profile = &document["appliedProfile"];
    if !profile.is_object() {
        return;
    }
    for section in ["recommendations", "requirements"] {
        if !child_compatible(&profile[section]) {
            refine.at_path(
                &[json!("appliedProfile"), json!(section)],
                "Child-prohibited profile contribution",
            );
        }
    }
}

/// Whether a reset pointer names a setting that can be removed on its own.
fn resettable(pointer: &str) -> bool {
    let Some(relative) = pointer.strip_prefix("/overrides") else {
        return false;
    };
    let below = |base: &str| {
        relative
            .strip_prefix(base)
            .is_some_and(|rest| rest.starts_with('/'))
    };
    let below_child_model = relative.strip_prefix("/subagents/").is_some_and(|rest| {
        rest.split_once('/')
            .is_some_and(|(_, rest)| rest.starts_with("model/"))
    });
    if below("/model") || below("/tools/bash/settings/autoPromotion") || below_child_model {
        return false;
    }
    let mut shape: &Shape = LeadSettingsOverrides::shape();
    // The key schema of the record `shape` is.
    let mut rules: &[crate::shape::Rule] = &[];
    for key in relative.split('/').skip(1) {
        let key = key.replace("~1", "/").replace("~0", "~");
        while let Shape::Ruled(_, inner) = shape {
            shape = inner();
        }
        match shape {
            Shape::Object(object) => {
                let Some(field) = object.fields.iter().find(|field| field.name == key) else {
                    return false;
                };
                shape = (field.shape)();
                rules = field.rules;
            }
            Shape::Record(item) if key_accepted(rules, &key) => {
                shape = item();
                rules = &[];
            }
            _ => return false,
        }
    }
    true
}

/// The operations of a settings mutation must not overlap and must name
/// canonical settings.
pub(crate) fn settings_mutation(mutation: &mut Value, refine: &mut Refine) {
    let resets: Vec<&str> = mutation["resets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut operations: Vec<String> = settings_paths(&mutation["changes"])
        .iter()
        .map(|path| format!("/overrides{path}"))
        .collect();
    operations.extend(resets.iter().map(|&path| path.to_owned()));
    let overlapping = operations.iter().enumerate().any(|(index, path)| {
        operations[index + 1..]
            .iter()
            .any(|other| nested(path, other))
    });
    // The reference applies the mutation and catches, which parses the changes
    // again: whatever refused them refuses the mutation too.
    if refine.refused_values() || overlapping || !resets.iter().all(|path| resettable(path)) {
        refine.add("Invalid, overlapping or non-canonical mutation paths");
    }
}

pub(crate) fn creation_mutation(mutation: &mut Value, refine: &mut Refine) {
    let mut seen = HashSet::new();
    let overlapping = mutation["resets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .any(|path| {
            !seen.insert(path)
                || path
                    .strip_prefix("/overrides/")
                    .is_some_and(|key| mutation["changes"].get(key).is_some())
        });
    if overlapping {
        refine.add("Overlapping creation preference operations");
    }
}
