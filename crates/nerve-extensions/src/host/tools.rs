//! The extensions' direct tools. Port of `tools/src/extension-host/direct-tools.ts`.

use super::code::ExtensionCode;
use super::definition::{Extension, ToolData};
use super::session::{CodeHandler, ExtensionSession, Target};
use crate::quick::{
    Handler, HostErrorCode, NestedAuthorizer, NestedCheck, NestedRequest, Registry, RunEnv,
    SdkError, check_declared_risk, report,
};
use crate::script::MethodRisk;
use serde_json::{Map, Value, json};
use std::sync::Arc;

const MAX_SECTIONS_CHARS: usize = 64_000;

/// The view of a tool that declares none.
pub fn view_of(tool: &ToolData) -> Value {
    tool.view
        .clone()
        .unwrap_or_else(|| json!({ "sections": [{ "id": "result", "type": "text" }] }))
}

/// The risk of a tool: its own, or its method's.
pub fn risk_of(extension: &Extension, tool: &ToolData) -> MethodRisk {
    let bound = tool.method.as_deref().and_then(|method| {
        let (namespace, path) = method.split_once('.')?;
        let data = extension.namespace(namespace)?.methods.get(path)?;
        serde_json::from_value(data["risk"].clone()).ok()
    });
    bound.or(tool.risk).unwrap_or(MethodRisk::Destructive)
}

fn render(value: &Value) -> String {
    match value {
        Value::Null => "(no result)".to_owned(),
        Value::String(text) => text.clone(),
        other => nerve_compat::json::stringify_pretty(other).unwrap_or_default(),
    }
}

/// `{ content, details }` of one call. The session of `env` must be set.
pub async fn run_tool(
    extension: &Arc<Extension>,
    name: &str,
    args: Value,
    env: &Arc<RunEnv>,
    registry: &Registry,
    authorizer: &Arc<dyn NestedAuthorizer>,
) -> Result<Value, SdkError> {
    let unavailable = |message: String| SdkError::new(HostErrorCode::BadRequest, message);
    let tool = extension
        .tool(name)
        .ok_or_else(|| unavailable(format!("{name}: not available in this project")))?;
    let session: Arc<ExtensionSession> = env
        .host
        .ports
        .extension_host
        .clone()
        .ok_or_else(|| unavailable("Extensions are not available in this context.".into()))?;
    let own: CodeHandler;
    let (handler, operation): (&dyn Handler, String) = match &tool.method {
        Some(method) => {
            let found = registry.find(method).ok_or_else(|| {
                unavailable(format!(
                    "{}: tool {name} is bound to unknown method {method}.",
                    extension.id
                ))
            })?;
            (found.handler.as_ref(), method.clone())
        }
        None => {
            own = CodeHandler {
                extension: extension.clone(),
                target: Target::Tool(name.to_owned()),
                risk: risk_of(extension, tool),
            };
            (&own, format!("{}.{name}", extension.id))
        }
    };
    let prepared = handler.prepare(vec![args], env).await?;
    check_declared_risk(&operation, risk_of(extension, tool), &prepared.checks)
        .map_err(|message| SdkError::new(HostErrorCode::ServerError, message))?;
    for check in &prepared.checks {
        let request = match check {
            NestedCheck::Direct(check) if check.tool_name == name => continue,
            NestedCheck::Direct(check) => NestedRequest::Tool {
                tool_name: check.tool_name.clone(),
                args: check.args.clone(),
            },
            NestedCheck::Operation(check) => NestedRequest::Operation {
                operation: check.operation.clone(),
                targets: check.targets.clone(),
                risk: check.risk,
            },
        };
        authorizer.authorize(request).await?;
    }
    let resource = prepared.resource;
    let value = prepared.run.await.map_err(|mut error| {
        if error.code == HostErrorCode::Forbidden && !resource.is_empty() {
            error.message = format!("{name}: no access to {resource}");
        }
        error
    })?;
    let (changes, artifacts) = {
        let report = env.report.lock().unwrap();
        (report::reconcile(&report.changes), report.artifacts.clone())
    };
    let presented = if tool.present && !value.is_null() {
        let code: Arc<ExtensionCode> = session.code(extension);
        let given: Map<String, Value> = [
            ("tool".to_owned(), Value::from(name)),
            ("output".to_owned(), value.clone()),
        ]
        .into_iter()
        .collect();
        code.invoke("present", given, None, None).await?
    } else {
        Value::Null
    };
    let text = presented["text"]
        .as_str()
        .map_or_else(|| render(&value), str::to_owned);
    let view = view_of(tool);
    let sections = view["sections"].as_array().cloned().unwrap_or_default();
    let shown = match presented["sections"].as_object() {
        Some(shown) => shown.clone(),
        None => {
            let mut shown = Map::new();
            if let Some(first) = sections.first() {
                let prose = first["type"] == "text" || first["type"] == "markdown";
                let value = if prose {
                    Value::from(text.clone())
                } else {
                    value
                };
                shown.insert(first["id"].as_str().unwrap_or_default().to_owned(), value);
            }
            shown
        }
    };
    let declared: Vec<Value> = sections
        .iter()
        .filter_map(|section| {
            let value = shown.get(section["id"].as_str()?)?;
            let mut entry = json!({ "id": section["id"], "type": section["type"] });
            if section["label"].as_str().is_some_and(|l| !l.is_empty()) {
                entry["label"] = section["label"].clone();
            }
            entry["value"] = value.clone();
            Some(entry)
        })
        .collect();
    let size = nerve_compat::utf16::len(&nerve_compat::json::stringify_value(&Value::Array(
        declared.clone(),
    )));
    let carried = if size <= MAX_SECTIONS_CHARS {
        declared
    } else {
        Vec::new()
    };
    let mut content = vec![text];
    content.extend(report::lines(&artifacts, &changes));
    let mut details = json!({
        "extension": extension.id,
        "tool": name,
        "sections": carried,
    });
    let links = sections.iter().find(|section| section["type"] == "links");
    if let Some(results) = links
        .and_then(|links| shown.get(links["id"].as_str()?))
        .filter(|results| results.is_array())
    {
        details["results"] = results.clone();
        if let Some(extra) = presented["details"].as_object() {
            for (key, value) in extra {
                details[key.as_str()] = value.clone();
            }
        }
    }
    details["artifacts"] = artifacts
        .iter()
        .map(|artifact| {
            let mut entry = json!({
                "handle": artifact.handle,
                "path": artifact.path.display().to_string(),
                "bytes": artifact.bytes,
                "mediaType": artifact.media_type,
            });
            if let Some((width, height)) = artifact.size {
                entry["width"] = width.into();
                entry["height"] = height.into();
            }
            entry
        })
        .collect();
    details["created"] = json!(changes.created);
    details["updated"] = json!(changes.updated);
    details["deleted"] = json!(changes.deleted);
    Ok(json!({ "content": content.join("\n"), "details": details }))
}
