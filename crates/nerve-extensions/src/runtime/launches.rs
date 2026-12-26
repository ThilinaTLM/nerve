//! `launches.*`: the project's launches. Catalog writes go through the server, so the
//! agent never edits `definitions.json`; starts are checked as the command they run.

use super::launch_wait::{self, wait_for_output};
use super::ports::{LaunchSelector, LaunchesAgent};
use super::{Call, direct, invalid, operation, port, prepared};
use crate::quick::{PreparedCall, SdkError};
use crate::script::MethodRisk;
use futures::future::BoxFuture;
use serde_json::{Map, Value, json};
use std::sync::Arc;

const TARGET: &str = "launches:catalog/project";

type Agent = Arc<dyn LaunchesAgent>;

fn agent(call: &Call) -> Result<Agent, SdkError> {
    port(
        &call.env.host.ports.launches,
        "use the project's launches (no launches port)",
    )
}

/// A string option; with `nullable`, `null` is kept.
fn text(call: &Call, name: &str, nullable: bool) -> Result<Option<Value>, SdkError> {
    match call.options.get(name) {
        None => Ok(None),
        Some(value) if value.is_string() || (nullable && value.is_null()) => {
            Ok(Some(value.clone()))
        }
        Some(_) => Err(invalid(format!(
            "{name} must be a string{}.",
            if nullable { " or null" } else { "" }
        ))),
    }
}

fn non_blank(value: Option<Value>) -> Option<String> {
    match value {
        Some(Value::String(s)) if !nerve_compat::text::trim(&s).is_empty() => Some(s),
        _ => None,
    }
}

fn name(call: &Call) -> Result<String, SdkError> {
    non_blank(text(call, "name", false)?).ok_or_else(|| {
        invalid(
            "name is required: the label shown in the Launches panel, or an id from launches.list().",
        )
    })
}

fn selector(call: &Call) -> Result<LaunchSelector, SdkError> {
    let name = non_blank(text(call, "name", false)?);
    let run_id = non_blank(text(call, "runId", false)?);
    if name.is_none() && run_id.is_none() {
        return Err(invalid(
            "name is required (the label shown in the Launches panel), or a runId from launches.list().",
        ));
    }
    Ok(LaunchSelector { name, run_id })
}

fn label(target: &LaunchSelector) -> String {
    match &target.name {
        Some(name) => Value::from(name.as_str()).to_string(),
        None => format!("run {}", target.run_id.as_deref().unwrap_or_default()),
    }
}

fn quoted(name: &str) -> String {
    format!("launch {}", Value::from(name))
}

/// The given definition fields, without the absent ones.
fn fields(call: &Call) -> Result<Map<String, Value>, SdkError> {
    let port = call.options.get("port");
    if port.is_some_and(|p| !p.is_null() && !p.is_number()) {
        return Err(invalid("port must be a number or null."));
    }
    let policy = call.options.get("runPolicy");
    if policy.is_some_and(|p| !matches!(p.as_str(), Some("single" | "concurrent"))) {
        return Err(invalid(r#"runPolicy must be "single" or "concurrent"."#));
    }
    let entries = [
        ("label", text(call, "label", true)?),
        ("command", text(call, "command", false)?),
        ("cwd", text(call, "cwd", true)?),
        ("port", port.cloned()),
        ("runPolicy", policy.cloned()),
    ];
    Ok(entries
        .into_iter()
        .filter_map(|(key, value)| Some((key.to_string(), value?)))
        .collect())
}

fn placement(call: &Call) -> Result<Map<String, Value>, SdkError> {
    let entries = [
        ("folder", text(call, "folder", true)?),
        ("before", text(call, "before", false)?),
    ];
    Ok(entries
        .into_iter()
        .filter_map(|(key, value)| Some((key.to_string(), value?)))
        .collect())
}

/// A call to the port, checked as `checks`.
fn ask(
    call: &Call,
    checks: Vec<crate::quick::NestedCheck>,
    resource: impl Into<String>,
    ask: impl FnOnce(Agent) -> BoxFuture<'static, Result<Value, SdkError>> + Send + 'static,
) -> PreparedCall {
    let agent = agent(call);
    prepared(checks, resource, Box::pin(async move { ask(agent?).await }))
}

/// A catalog write: one operation on the catalog.
fn write(
    call: &Call,
    method: &str,
    summary: String,
    resource: impl Into<String>,
    run: impl FnOnce(Agent) -> BoxFuture<'static, Result<Value, SdkError>> + Send + 'static,
) -> PreparedCall {
    let check = operation(method, vec![TARGET.to_string()], MethodRisk::Write, summary);
    ask(call, vec![check], resource, run)
}

pub(super) fn list(call: Call) -> Result<PreparedCall, SdkError> {
    Ok(ask(&call, Vec::new(), "launches", |agent| {
        Box::pin(async move { agent.list().await })
    }))
}

/// A launch that cannot be resolved also says how the method is called.
fn taught(mut error: SdkError) -> SdkError {
    error.teach = true;
    error
}

/// `start` and `restart`: resolved first, then checked as the bash command they run.
pub(super) async fn start(call: Call, restart: bool) -> Result<PreparedCall, SdkError> {
    let target = selector(&call)?;
    let wait = launch_wait::parse(&call.options)?;
    let agent = agent(&call)?;
    let prepared_start = agent.prepare_start(target, restart).await.map_err(taught)?;
    let name = prepared_start.name;
    let checks = prepared_start
        .process
        .map(|(command, cwd)| {
            let verb = if restart { "Restart" } else { "Start" };
            let place = cwd
                .as_ref()
                .map_or_else(String::new, |cwd| format!(" (in {cwd})"));
            let summary = format!("{verb} {}: {command}{place}", quoted(&name));
            let mut args = json!({ "command": command });
            if let Some(cwd) = cwd {
                args["cwd"] = cwd.into();
            }
            direct("bash", args, summary)
        })
        .into_iter()
        .collect();
    let start = prepared_start.start;
    Ok(prepared(
        checks,
        quoted(&name),
        Box::pin(async move {
            let mut started = start.await?;
            let Some(wait) = wait else {
                return Ok(started);
            };
            let run_id = started["runId"].as_str().unwrap_or_default().to_string();
            let waited = wait_for_output(agent.as_ref(), &run_id, &wait).await?;
            let name = started["name"].clone();
            if let (Some(started), Value::Object(run)) = (started.as_object_mut(), waited.run) {
                started.extend(run);
            }
            started["name"] = name;
            started["matched"] = waited.matched.into();
            started["output"] = waited.output.into();
            Ok(started)
        }),
    ))
}

pub(super) async fn stop(call: Call) -> Result<PreparedCall, SdkError> {
    let target = selector(&call)?;
    let stop = agent(&call)?.prepare_stop(target).await.map_err(taught)?;
    let check = operation(
        "launches.stop",
        vec![stop.target],
        MethodRisk::ExternalWrite,
        format!("Stop {}", quoted(&stop.name)),
    );
    Ok(prepared(vec![check], quoted(&stop.name), stop.stop))
}

fn page(
    call: &Call,
    name: &str,
    min: f64,
    max: f64,
    message: &str,
) -> Result<Option<u64>, SdkError> {
    match call.options.get(name) {
        None => Ok(None),
        Some(value) => match value.as_f64() {
            Some(n) if n.fract() == 0.0 && n >= min && n <= max => Ok(Some(n as u64)),
            _ => Err(invalid(message)),
        },
    }
}

pub(super) fn logs(call: Call) -> Result<PreparedCall, SdkError> {
    let wait = launch_wait::parse(&call.options)?;
    if wait.is_some() && (call.options.contains_key("offset") || call.options.contains_key("lines"))
    {
        return Err(invalid(
            "offset and lines do not combine with waitFor: the output is the log tail up to the match.",
        ));
    }
    let target = selector(&call)?;
    let offset = page(
        &call,
        "offset",
        0.0,
        f64::INFINITY,
        "offset must be an integer of 0 or more.",
    )?;
    let limit = page(
        &call,
        "lines",
        1.0,
        500.0,
        "lines must be an integer from 1 to 500.",
    )?;
    let resource = format!("launch {}", label(&target));
    Ok(ask(&call, Vec::new(), resource, move |agent| {
        Box::pin(async move {
            let logs = agent.logs(target, offset, limit).await?;
            let Some(wait) = wait else {
                return Ok(logs);
            };
            let run_id = logs["run"]["runId"].as_str().unwrap_or_default();
            let waited = wait_for_output(agent.as_ref(), run_id, &wait).await?;
            Ok(json!({
                "run": waited.run,
                "output": waited.output,
                "matched": waited.matched,
            }))
        })
    }))
}

pub(super) fn create(call: Call) -> Result<PreparedCall, SdkError> {
    let mut input = fields(&call)?;
    let command = input
        .get("command")
        .and_then(Value::as_str)
        .filter(|c| !c.is_empty())
        .map(str::to_string);
    let Some(command) = command else {
        return Err(invalid(
            r#"command is required, e.g. { command: "pnpm dev" }."#,
        ));
    };
    input.extend(placement(&call)?);
    let shown = input
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or(&command);
    let summary = format!("Create launch {}: {command}", Value::from(shown));
    Ok(write(
        &call,
        "launches.create",
        summary,
        "launch definitions",
        |agent| Box::pin(async move { agent.create(input).await }),
    ))
}

pub(super) fn update(call: Call) -> Result<PreparedCall, SdkError> {
    let name = name(&call)?;
    let input = fields(&call)?;
    let command = input
        .get("command")
        .and_then(Value::as_str)
        .filter(|c| !c.is_empty())
        .map_or_else(String::new, |c| format!(": {c}"));
    let summary = format!("Update {}{command}", quoted(&name));
    Ok(write(
        &call,
        "launches.update",
        summary,
        quoted(&name),
        |agent| Box::pin(async move { agent.update(&name, input).await }),
    ))
}

pub(super) fn remove(call: Call) -> Result<PreparedCall, SdkError> {
    let name = name(&call)?;
    Ok(write(
        &call,
        "launches.remove",
        format!("Remove {}", quoted(&name)),
        quoted(&name),
        |agent| Box::pin(async move { agent.remove(&name).await }),
    ))
}

pub(super) fn create_folder(call: Call) -> Result<PreparedCall, SdkError> {
    let Some(label) = non_blank(text(&call, "label", false)?) else {
        return Err(invalid("label is required."));
    };
    let summary = format!("Create launch folder {}", Value::from(label.as_str()));
    let mut input = placement(&call)?;
    input.insert("label".to_string(), label.into());
    Ok(write(
        &call,
        "launches.folders.create",
        summary,
        "launch folders",
        |agent| Box::pin(async move { agent.create_folder(input).await }),
    ))
}

pub(super) fn move_entry(call: Call) -> Result<PreparedCall, SdkError> {
    let name = name(&call)?;
    let placement = placement(&call)?;
    let summary = format!("Move launch entry {}", Value::from(name.as_str()));
    Ok(write(
        &call,
        "launches.move",
        summary,
        quoted(&name),
        |agent| Box::pin(async move { agent.move_entry(&name, placement).await }),
    ))
}
