//! Declarations for `sdk.describe`, generated from the method tables: each method's
//! `signature` is a TypeScript method declaration, optionally preceded by a one-line
//! JSDoc comment. A declaration brings the shapes it names, from any namespace.

use super::registry::{Namespace, SdkMethod};
use crate::script::MethodRisk;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// The optional leading one-line `/** … */` comment and the declaration.
pub(super) fn parse_signature(signature: &str) -> (Option<&str>, &str) {
    let split = || {
        let body = signature.strip_prefix("/**")?;
        let end = body.find("*/")?;
        let doc = nerve_compat::text::trim(&body[..end]);
        (!doc.contains(['\n', '\r', '\u{2028}', '\u{2029}']))
            .then(|| (doc, nerve_compat::text::trim_start(&body[end + 2..])))
    };
    match split() {
        Some((doc, declaration)) => (Some(doc).filter(|d| !d.is_empty()), declaration),
        None => (None, signature),
    }
}

/// The one line of documentation of a method, with its destructive tag.
pub(super) fn doc_line(method: &SdkMethod) -> String {
    let tag = match method.risk {
        MethodRisk::Destructive if method.name() == "request" => "Destructive unless GET.",
        MethodRisk::Destructive => "Destructive.",
        _ => "",
    };
    let (doc, _) = parse_signature(&method.signature);
    [Some(tag).filter(|t| !t.is_empty()), doc]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Splits at `; name(`, the joint of overloads.
fn overloads<'a>(declaration: &'a str, name: &str) -> Vec<&'a str> {
    let head = format!("{name}(");
    let mut parts = Vec::new();
    let mut start = 0;
    for (at, _) in declaration.match_indices(';') {
        if at < start {
            continue;
        }
        let rest = nerve_compat::text::trim_start(&declaration[at + 1..]);
        if rest.starts_with(&head) {
            parts.push(&declaration[start..at]);
            start = declaration.len() - rest.len();
        }
    }
    parts.push(&declaration[start..]);
    parts
}

fn member(method: &SdkMethod, indent: &str, out: &mut Vec<String>) {
    let doc = doc_line(method);
    if !doc.is_empty() {
        out.push(format!("{indent}/** {doc} */"));
    }
    let (_, declaration) = parse_signature(&method.signature);
    for overload in overloads(declaration, method.name()) {
        let overload = overload.strip_suffix(';').unwrap_or(overload);
        out.push(format!("{indent}{overload};"));
    }
}

/// A method's declaration with its full path, on one line.
pub(super) fn declaration_line(method: &SdkMethod) -> String {
    let (_, declaration) = parse_signature(&method.signature);
    let rest = declaration.get(method.name().len()..).unwrap_or_default();
    format!("{}{rest}", method.full_name())
}

/// The methods grouped as `group -> methods`, in order of first appearance.
pub(super) fn group_methods<'a>(
    methods: impl IntoIterator<Item = &'a SdkMethod>,
) -> Vec<(&'a str, Vec<&'a SdkMethod>)> {
    let mut groups: Vec<(&str, Vec<&SdkMethod>)> = Vec::new();
    for method in methods {
        let group = method.path.rsplit_once('.').map_or("", |(group, _)| group);
        match groups.iter_mut().find(|(name, _)| *name == group) {
            Some((_, entries)) => entries.push(method),
            None => groups.push((group, vec![method])),
        }
    }
    groups
}

/// `jira.issues.search` becomes `issues: { search(...) }`; ungrouped methods sit
/// directly on the global.
fn object_body(methods: &[&SdkMethod], out: &mut Vec<String>) {
    let groups = group_methods(methods.iter().copied());
    for (group, entries) in groups.iter().filter(|(group, _)| !group.is_empty()) {
        out.push(format!("  {group}: {{"));
        for method in entries {
            member(method, "    ", out);
        }
        out.push("  };".into());
    }
    for (_, entries) in groups.iter().filter(|(group, _)| group.is_empty()) {
        for method in entries {
            member(method, "  ", out);
        }
    }
}

static DECLARATION_START: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:interface|type)\s+([0-9A-Za-z_]+)").expect("pattern"));
static COMMENT_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:/\*\*|//| \*)").expect("pattern"));
static TYPE_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u:\b)[A-Z][0-9A-Za-z_]*(?-u:\b)").expect("pattern"));

/// Top-level declarations of a types block by name, each with the comment lines
/// directly above it.
fn split_types(types: &str) -> Vec<(String, String)> {
    let mut chunks: Vec<(String, Vec<&str>)> = vec![(String::new(), Vec::new())];
    for line in types.split('\n') {
        if let Some(start) = DECLARATION_START.captures(line) {
            let mut lines = Vec::new();
            if let Some((_, previous)) = chunks.last_mut() {
                while previous.last().is_some_and(|l| COMMENT_LINE.is_match(l)) {
                    lines.extend(previous.pop());
                }
            }
            lines.reverse();
            lines.push(line);
            chunks.push((start[1].to_string(), lines));
        } else if let Some((_, lines)) = chunks.last_mut() {
            lines.push(line);
        }
    }
    // The unnamed head, unless it is all there is, is not a chunk of its own.
    chunks
        .into_iter()
        .skip(1)
        .map(|(name, lines)| {
            (
                name,
                nerve_compat::text::trim(&lines.join("\n")).to_string(),
            )
        })
        .collect()
}

/// Every namespace's shapes by name.
pub(super) fn type_pool(namespaces: &[Namespace]) -> HashMap<String, String> {
    namespaces
        .iter()
        .flat_map(|namespace| split_types(&namespace.types))
        .collect()
}

/// Type names the text mentions that exist in `pool`, transitively, in the order found.
fn closure(seeds: &str, pool: &HashMap<String, String>) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    let mut queue = vec![seeds];
    while let Some(text) = queue.pop() {
        for word in TYPE_NAME.find_iter(text) {
            if let Some((name, shape)) = pool.get_key_value(word.as_str())
                && seen.insert(name.as_str())
            {
                found.push(name.clone());
                queue.push(shape);
            }
        }
    }
    found
}

/// The methods a `describe` path selects: the namespace, one group or one method.
pub(super) fn methods_at<'a>(namespace: &'a Namespace, path: Option<&str>) -> Vec<&'a SdkMethod> {
    namespace
        .methods
        .iter()
        .filter(|method| {
            path.is_none_or(|path| {
                method.path == path
                    || method
                        .path
                        .strip_prefix(path)
                        .is_some_and(|rest| rest.starts_with('.'))
            })
        })
        .collect()
}

/// Declarations of a namespace, group or method: the shapes the declarations name (all
/// of its own for the whole namespace), then the `declare const` block.
pub(super) fn describe_declarations(
    namespace: &Namespace,
    pool: &HashMap<String, String>,
    path: Option<&str>,
) -> String {
    let methods = methods_at(namespace, path);
    let mut members = Vec::new();
    if let Some(chain) = &namespace.callable {
        members.push(format!("interface {} {{", chain.chain));
        members.push(chain.steps.clone());
        for method in &methods {
            member(method, "  ", &mut members);
        }
        members.push("}".into());
        members.push(chain.declaration.clone());
    } else {
        members.push(format!("declare const {}: {{", namespace.id));
        object_body(&methods, &mut members);
        members.push("};".into());
    }
    let members = members.join("\n");
    let mut shapes = Vec::new();
    if path.is_none() {
        shapes.extend(
            split_types(&namespace.types)
                .into_iter()
                .map(|(name, _)| name),
        );
    }
    for name in closure(&members, pool) {
        if !shapes.contains(&name) {
            shapes.push(name);
        }
    }
    let types = shapes
        .iter()
        .filter_map(|name| pool.get(name))
        .filter(|shape| !shape.is_empty())
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join("\n\n");
    let joined = [types, members]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    format!("{joined}\n")
}

#[cfg(test)]
#[path = "tests/dts.rs"]
mod tests;
