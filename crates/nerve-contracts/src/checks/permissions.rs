//! Checks of permission rules, rule sets, overlays and exceptions.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::text;
use crate::ToolName;
use crate::shape::Refine;

fn single_line(value: &str) -> bool {
    !value.contains(['\r', '\n', '\0'])
}

/// `/^[A-Za-z]:/`.
fn drive(path: &str) -> bool {
    matches!(path.as_bytes(), [letter, b':', ..] if letter.is_ascii_alphabetic())
}

/// Not a root-relative POSIX path.
fn escapes(path: &str) -> bool {
    path.contains('\\')
        || path.starts_with('/')
        || drive(path)
        || path.split('/').any(|p| p == "..")
}

pub(crate) fn relative_path(value: &mut Value, refine: &mut Refine) {
    if value
        .as_str()
        .is_some_and(|path| escapes(path) || path.contains('\0'))
    {
        refine.add("Paths must be normalized root-relative POSIX paths.");
    }
}

pub(crate) fn absolute_path(value: &mut Value, refine: &mut Refine) {
    let Some(path) = value.as_str() else {
        return;
    };
    let windows = drive(path) && matches!(path.as_bytes().get(2), Some(b'\\' | b'/'));
    if path.contains('\0') || (!path.starts_with('/') && !windows && !path.starts_with("\\\\")) {
        refine.add("External path targets must use absolute platform paths.");
    }
}

pub(crate) fn target_pattern(value: &mut Value, refine: &mut Refine) {
    if value.as_str().is_some_and(|pattern| !single_line(pattern)) {
        refine.add("Target patterns must be a single line.");
    }
}

pub(crate) fn target_matcher(matcher: &mut Value, refine: &mut Refine) {
    let kind = matcher.get("kind").and_then(Value::as_str);
    let rooted = matcher.get("root").is_some();
    if (matcher.get("scope").is_some() || rooted) && kind.is_some_and(|kind| kind != "path") {
        refine.add("Path scope and root require a path target matcher.");
    }
    if (kind == Some("path") || rooted)
        && matcher
            .get("pattern")
            .and_then(Value::as_str)
            .is_some_and(escapes)
    {
        refine.at_path(
            &[json!("pattern")],
            "Path patterns must be root-relative POSIX globs.",
        );
    }
}

pub(crate) fn rule(rule: &mut Value, refine: &mut Refine) {
    if text(rule, "enforcement") == "guardrail" && text(rule, "decision") == "allow" {
        refine.at_path(&[json!("decision")], "Guardrails may only prompt or deny.");
    }
}

fn items<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value[key].as_array().into_iter().flatten()
}

/// Rule ids and priorities of one owning source.
fn unique_rules(owner: &Value, refine: &mut Refine) {
    let mut priorities = HashSet::new();
    let mut ids = HashSet::new();
    for (index, rule) in items(owner, "rules").enumerate() {
        if !ids.insert(text(rule, "id")) {
            refine.at_path(
                &[json!("rules"), json!(index), json!("id")],
                "Rule IDs must be unique within their owning source.",
            );
        }
        if !priorities.insert((text(rule, "enforcement"), rule["priority"].to_string())) {
            refine.at_path(
                &[json!("rules"), json!(index), json!("priority")],
                "Priorities must be unique within each enforcement class.",
            );
        }
    }
}

pub(crate) fn rule_set(set: &mut Value, refine: &mut Refine) {
    unique_rules(set, refine);
    for (index, rule) in items(set, "rules").enumerate() {
        if text(rule, "enforcement") == "guardrail" {
            refine.at_path(
                &[json!("rules"), json!(index), json!("enforcement")],
                "Rule sets may contain only overridable rules.",
            );
        }
    }
}

pub(crate) fn overlay(overlay: &mut Value, refine: &mut Refine) {
    unique_rules(overlay, refine);
}

pub(crate) fn overlay_document(document: &mut Value, refine: &mut Refine) {
    let mut ids = HashSet::new();
    let mut rules = 0;
    for (index, overlay) in items(document, "overlays").enumerate() {
        if !ids.insert(text(overlay, "ruleSetId")) {
            refine.at_path(
                &[json!("overlays"), json!(index), json!("ruleSetId")],
                "Overlay rule-set IDs must be unique within a document.",
            );
        }
        rules += items(overlay, "rules").count();
    }
    if rules > 256 {
        refine.at_path(
            &[json!("overlays")],
            "Permission overlay documents may contain at most 256 rules.",
        );
    }
}

/// An exception names a core tool.
pub(crate) fn exception_tool(value: &mut Value, refine: &mut Refine) {
    if serde_json::from_value::<ToolName>(value.clone()).is_err() {
        refine.custom_type(
            "Not a core tool. Extension tools are targeted by operation: use tool \"quick_script\" with the operation as the rule, for example \"search.web\".",
        );
    }
}

/// A dotted path whose segments are names or `*`.
fn operation_glob(rule: &str) -> bool {
    rule.split('.').all(|segment| {
        segment == "*"
            || (segment.starts_with(|c: char| c.is_ascii_alphabetic())
                && segment.chars().all(|c| c.is_ascii_alphanumeric()))
    })
}

pub(crate) fn exception(exception: &mut Value, refine: &mut Refine) {
    let tool = text(exception, "tool");
    let rule = text(exception, "rule");
    let mut refuse = |message: &str| refine.add_at(message, &[json!("rule")]);
    if !single_line(rule) {
        refuse("Permission rules must be a single line.");
    }
    match tool {
        "read" | "edit" | "write" | "grep" | "find" | "ls" => {
            if escapes(rule) {
                refuse("Path rules must be project-relative POSIX globs.");
            }
        }
        "bash" => {
            if rule == "*" {
                refuse("Bash rules must use a focused command glob.");
            }
        }
        "quick_script" => {
            if !operation_glob(rule) {
                refuse(
                    "Quick Script rules must be an operation glob such as 'namespace.items.*' (dotted path; '*' segments).",
                );
            }
        }
        "web_fetch" => {
            if !rule.contains("://") {
                refuse("Web Fetch rules must include a URL scheme glob.");
            }
        }
        _ => {
            if rule != "*" {
                refuse("Whole-tool permission rules must be '*'.");
            }
        }
    }
}

pub(crate) fn unique_exceptions(list: &mut Value, refine: &mut Refine) {
    let mut ids = HashSet::new();
    for (index, exception) in list.as_array().into_iter().flatten().enumerate() {
        let id = text(exception, "id");
        if !ids.insert(id) {
            refine.add_at(
                &format!("Duplicate permission exception id '{id}'"),
                &[json!(index), json!("id")],
            );
        }
    }
}
