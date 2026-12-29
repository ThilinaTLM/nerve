//! `configuration.*`: validate the configuration files the agent edited by hand and make
//! Nerve re-read them. Neither writes a file or grants trust.

use super::ports::ConfigurationAgent;
use super::{Call, invalid, operation, port, prepared};
use crate::quick::{PreparedCall, SdkError};
use crate::script::MethodRisk;
use futures::future::BoxFuture;
use serde_json::{Map, Value};
use std::sync::Arc;

/// The values a `list` filter may have. A misspelt one would match nothing and read as
/// "nothing configured".
const FILTERS: [(&str, &[&str]); 3] = [
    (
        "kind",
        &[
            "agent-preferences",
            "agent-profile",
            "rule-set",
            "permission-overlay",
            "launch-catalog",
            "mcp-servers",
            "skill",
            "prompt-suggestion",
            "prompt-template",
            "extension",
        ],
    ),
    ("scope", &["builtin", "user", "project", "conversation"]),
    (
        "state",
        &[
            "active",
            "disabled",
            "shadowed",
            "invalid",
            "incompatible",
            "needs_review",
            "declined",
        ],
    ),
];

fn agent(call: &Call) -> Result<Arc<dyn ConfigurationAgent>, SdkError> {
    port(
        &call.env.host.ports.configuration,
        "check or reload configuration (no configuration port)",
    )
}

/// An unchecked call to the port.
fn ask(
    call: &Call,
    resource: impl Into<String>,
    ask: impl FnOnce(Arc<dyn ConfigurationAgent>) -> BoxFuture<'static, Result<Value, SdkError>>
    + Send
    + 'static,
) -> PreparedCall {
    let agent = agent(call);
    prepared(
        Vec::new(),
        resource,
        Box::pin(async move { ask(agent?).await }),
    )
}

pub(super) fn describe(call: Call) -> Result<PreparedCall, SdkError> {
    Ok(ask(&call, "configuration", |agent| {
        Box::pin(async move { agent.describe().await })
    }))
}

pub(super) fn list(call: Call) -> Result<PreparedCall, SdkError> {
    for (key, allowed) in FILTERS {
        let Some(value) = call.options.get(key) else {
            continue;
        };
        if !value.as_str().is_some_and(|v| allowed.contains(&v)) {
            let listed: Vec<String> = allowed.iter().map(|v| format!("\"{v}\"")).collect();
            return Err(invalid(format!(
                "{key} must be one of {}.",
                listed.join(", ")
            )));
        }
    }
    let filter = call.options.clone();
    Ok(ask(&call, "configuration", |agent| {
        Box::pin(async move { agent.list(filter).await })
    }))
}

pub(super) fn tools(call: Call) -> Result<PreparedCall, SdkError> {
    Ok(ask(&call, "configuration", |agent| {
        Box::pin(async move { agent.tools().await })
    }))
}

pub(super) fn explain(call: Call) -> Result<PreparedCall, SdkError> {
    let Some(tool) = call
        .options
        .get("tool")
        .and_then(Value::as_str)
        .filter(|tool| !tool.is_empty())
        .map(str::to_string)
    else {
        return Err(invalid(
            "tool must be a tool name; see configuration.tools.list().",
        ));
    };
    let args = match call.options.get("args") {
        None => Map::new(),
        Some(Value::Object(args)) => args.clone(),
        Some(_) => return Err(invalid("args must be an object.")),
    };
    Ok(ask(&call, tool.clone(), |agent| {
        Box::pin(async move { agent.explain(&tool, args).await })
    }))
}

fn scope(call: &Call) -> Result<String, SdkError> {
    match call.options.get("scope").and_then(Value::as_str) {
        Some(scope @ ("user" | "project")) => Ok(scope.to_string()),
        _ => Err(invalid(r#"scope must be "user" or "project"."#)),
    }
}

pub(super) fn check(call: Call) -> Result<PreparedCall, SdkError> {
    let scope = scope(&call)?;
    Ok(ask(&call, format!("{scope} configuration"), |agent| {
        Box::pin(async move { agent.check(&scope).await })
    }))
}

pub(super) fn reload(call: Call) -> Result<PreparedCall, SdkError> {
    let scope = scope(&call)?;
    // Re-reads local files and changes none; the write that changed them was checked.
    let check = operation(
        "configuration.reload",
        vec![format!("configuration:scope/{scope}")],
        MethodRisk::Read,
        format!("Reload {scope} configuration"),
    );
    let mut prepared = ask(&call, format!("{scope} configuration"), |agent| {
        Box::pin(async move { agent.reload(&scope).await })
    });
    prepared.checks.push(check);
    Ok(prepared)
}
