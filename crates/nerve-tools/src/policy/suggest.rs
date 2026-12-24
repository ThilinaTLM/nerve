//! The "allow this again" rules offered with an approval.

use nerve_contracts::{PermissionRule, StaticToolRisk};
use serde_json::{Map, Value, json};

use super::compose::{canonical, sha256_hex};
use super::{PermissionRequest, PolicyError};

/// A path or URL as a glob that matches only itself.
pub(super) fn escape_glob(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for c in value.chars() {
        if matches!(c, '?' | '*' | '[' | '{') {
            escaped.extend(['[', c, ']']);
        } else {
            escaped.push(c);
        }
    }
    escaped
}

fn is_primitive(value: &Value) -> bool {
    value.is_string() || value.is_number() || value.is_boolean()
}

/// A URL with credentials, a query or a fragment may carry a secret.
fn may_hold_secret(url: &str) -> bool {
    nerve_net::Url::parse(url).is_ok_and(|url| {
        !url.username().is_empty()
            || url.password().is_some_and(|p| !p.is_empty())
            || url.query().is_some_and(|q| !q.is_empty())
            || url.fragment().is_some_and(|f| !f.is_empty())
    })
}

pub(super) fn suggest_rules(
    request: &PermissionRequest,
    risk: StaticToolRisk,
) -> Result<Vec<PermissionRule>, PolicyError> {
    // A script's primary argument is its whole text; operation rules are suggested instead.
    if request.tool_name == "quick_script" && request.operation.is_none() {
        return Ok(Vec::new());
    }
    let primary = request.primary_argument.as_ref().filter(|value| {
        is_primitive(value)
            || value
                .as_array()
                .is_some_and(|list| list.iter().all(is_primitive))
    });
    let target = match request.targets.as_slice() {
        [only] => Some(only),
        _ => None,
    };
    let text = |key: &str| {
        target
            .and_then(|target| target[key].as_str())
            .unwrap_or_default()
    };
    let kind = text("kind");
    if kind == "url" && may_hold_secret(text("normalizedUrl")) {
        return Ok(Vec::new());
    }
    if primary.is_none() && matches!(risk, StaticToolRisk::Destructive | StaticToolRisk::Secret) {
        return Ok(Vec::new());
    }
    let mut when = Map::new();
    when.insert("toolNames".to_owned(), json!([request.tool_name]));
    let mut on_targets = |matcher: Value| json!({ "quantifier": "all", "matcher": matcher });
    let targets = match kind {
        "path" if target.is_some_and(|t| t.get("root").is_some()) => Some(on_targets(json!({
            "kind": "path",
            "access": text("access"),
            "scope": text("scope"),
            "root": text("root"),
            "pattern": escape_glob(text("relativePath")),
        }))),
        "url" => Some(on_targets(json!({
            "kind": "url",
            "access": text("access"),
            "pattern": escape_glob(text("normalizedUrl")),
        }))),
        "agent" => Some(on_targets(json!({
            "kind": "agent",
            "pattern": escape_glob(text("agentId")),
        }))),
        "resource" => Some(on_targets(json!({
            "kind": "resource",
            "pattern": escape_glob(text("value")),
        }))),
        _ => None,
    };
    if (targets.is_none() || kind == "resource")
        && let Some(primary) = primary
    {
        when.insert(
            "primaryArgument".to_owned(),
            json!({ "operator": "equals", "value": primary }),
        );
    }
    if let Some(targets) = targets {
        when.insert("targets".to_owned(), targets);
    }
    let digest = sha256_hex(&canonical(
        &json!({ "toolName": request.tool_name, "when": when }),
    ));
    let rule = json!({
        "id": format!("allow-{}-{}", request.tool_name, &digest[..16]),
        "description": format!("Allow the same {} request.", request.tool_name),
        "enabled": true,
        "priority": 0,
        "enforcement": "overridable",
        "when": when,
        "decision": "allow",
    });
    Ok(vec![serde_json::from_value(rule)?])
}
