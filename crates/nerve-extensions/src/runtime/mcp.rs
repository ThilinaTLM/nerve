//! `mcp.*`: the tools and resources of the configured MCP servers. A tool call is one
//! operation per server and tool; its effect is unknown, so it is declared destructive.

use super::mcp_search::{DEFAULT_LIMIT, MAX_LIMIT, rank, to_match};
use super::ports::McpAgent;
use super::{Call, artifacts, failed, invalid, operation, port, prepared};
use crate::quick::{HostErrorCode, NestedCheck, NestedRequest, PreparedCall, RunEnv, SdkError};
use crate::script::MethodRisk;
use futures::StreamExt;
use futures::future::BoxFuture;
use regex::Regex;
use serde_json::{Map, Value, json};
use std::sync::{Arc, LazyLock};

const SERVER_REQUIRED: &str = "server is required: a server name from mcp.servers.list().";
const SEARCH_PARALLEL: usize = 4;
/// Servers a call without `server` leaves alone: not started until the user acts.
const SKIPPED: [&str; 3] = ["disabled", "needs_review", "declined"];

type Agent = Arc<dyn McpAgent>;
type Answer = Result<Value, SdkError>;

fn agent(call: &Call) -> Result<Agent, SdkError> {
    port(&call.env.host.ports.mcp, "reach MCP servers (no MCP port)")
}

/// A non-empty string option; without `required` it may be absent.
fn text(call: &Call, name: &str, required: Option<&str>) -> Result<Option<String>, SdkError> {
    match call.options.get(name) {
        None if required.is_none() => Ok(None),
        Some(Value::String(s)) if !nerve_compat::text::trim(s).is_empty() => Ok(Some(s.clone())),
        _ => Err(invalid(required.map_or_else(
            || format!("{name} must be a non-empty string when given."),
            str::to_string,
        ))),
    }
}

fn required(call: &Call, name: &str, message: &str) -> Result<String, SdkError> {
    Ok(text(call, name, Some(message))?.unwrap_or_default())
}

/// An `external_read` check of `method` on the server, when one is named.
fn read_check(method: &str, server: Option<&str>, summary: String) -> NestedCheck {
    let targets = server.map(server_target).into_iter().collect();
    operation(method, targets, MethodRisk::ExternalRead, summary)
}

fn server_target(server: &str) -> String {
    format!("mcp:server/{server}")
}

fn ask(
    call: &Call,
    checks: Vec<NestedCheck>,
    resource: impl Into<String>,
    ask: impl FnOnce(Agent, Arc<RunEnv>) -> BoxFuture<'static, Answer> + Send + 'static,
) -> PreparedCall {
    let (agent, env) = (agent(call), call.env.clone());
    prepared(
        checks,
        resource,
        Box::pin(async move { ask(agent?, env).await }),
    )
}

#[derive(Clone, Copy)]
enum Listing {
    Tools,
    Resources,
}

async fn list_one(
    agent: &Agent,
    env: &RunEnv,
    listing: Listing,
    server: &str,
) -> Result<Vec<Value>, SdkError> {
    match listing {
        Listing::Tools => agent.list_tools(server, &env.cancel).await,
        Listing::Resources => agent.list_resources(server, &env.cancel).await,
    }
}

/// The items of `server`, or of every connected, idle or failed one, each checked as the
/// call would be with that server named. A server that cannot be used becomes a note.
async fn each_server(
    agent: &Agent,
    env: &Arc<RunEnv>,
    method: &str,
    server: Option<&str>,
    listing: Listing,
) -> Result<Vec<Value>, SdkError> {
    if let Some(server) = server {
        return list_one(agent, env, listing, server).await;
    }
    let all = agent.list_servers().await?;
    let skipped = |s: &Value| s["state"].as_str().is_some_and(|s| SKIPPED.contains(&s));
    let name = |s: &Value| s["name"].as_str().unwrap_or_default().to_string();
    let servers: Vec<String> = all.iter().filter(|s| !skipped(s)).map(name).collect();
    // A second row of a name that works is not "not used".
    let unused: Vec<&Value> = all
        .iter()
        .filter(|s| skipped(s) && !servers.contains(&name(s)))
        .collect();
    if !unused.is_empty() {
        let mut pages: Vec<&str> = Vec::new();
        for server in &unused {
            let page = if server["scope"] == "project" {
                "Settings → MCP servers, project column"
            } else {
                "Settings → MCP servers, User column"
            };
            if !pages.contains(&page) {
                pages.push(page);
            }
        }
        let names: Vec<String> = unused
            .iter()
            .map(|s| format!("{} ({})", name(s), s["state"].as_str().unwrap_or_default()))
            .collect();
        let note = format!(
            "MCP servers not used: {}. Only the user can turn them on or approve them, in {}.",
            names.join(", "),
            pages.join(" or ")
        );
        env.change(|changes| changes.notes.push(note));
    }
    let results: Vec<Result<Vec<Value>, SdkError>> = futures::stream::iter(servers.clone())
        .map(|server| async move {
            let Some(authorizer) = &env.host.ports.authorizer else {
                return Err(failed("nested authorization is unavailable"));
            };
            authorizer
                .authorize(NestedRequest::Operation {
                    operation: method.to_string(),
                    targets: vec![server_target(&server)],
                    risk: MethodRisk::ExternalRead,
                })
                .await?;
            list_one(agent, env, listing, &server).await
        })
        .buffered(SEARCH_PARALLEL)
        .collect()
        .await;
    let mut items = Vec::new();
    for (server, result) in servers.iter().zip(results) {
        match result {
            Ok(found) => items.extend(found),
            Err(error) => {
                let note = format!(
                    "MCP server {} skipped: {}",
                    Value::from(server.as_str()),
                    error.message
                );
                env.change(|changes| changes.notes.push(note));
            }
        }
    }
    Ok(items)
}

pub(super) fn servers(call: Call) -> Result<PreparedCall, SdkError> {
    Ok(ask(&call, Vec::new(), "MCP servers", |agent, _| {
        Box::pin(async move { Ok(agent.list_servers().await?.into()) })
    }))
}

fn listing(
    call: Call,
    method: &'static str,
    listing: Listing,
    what: &str,
) -> Result<PreparedCall, SdkError> {
    let server = text(&call, "server", None)?;
    let summary = match &server {
        Some(server) => format!("List {what} of {server}"),
        None => format!("List MCP {what}"),
    };
    let check = read_check(method, server.as_deref(), summary.clone());
    Ok(ask(&call, vec![check], summary, move |agent, env| {
        Box::pin(async move {
            let items = each_server(&agent, &env, method, server.as_deref(), listing).await?;
            Ok(items.into())
        })
    }))
}

pub(super) fn tools(call: Call) -> Result<PreparedCall, SdkError> {
    listing(call, "mcp.tools.list", Listing::Tools, "tools")
}

pub(super) fn resources(call: Call) -> Result<PreparedCall, SdkError> {
    listing(call, "mcp.resources.list", Listing::Resources, "resources")
}

pub(super) fn search(call: Call) -> Result<PreparedCall, SdkError> {
    let limit = match call.options.get("limit").filter(|l| !l.is_null()) {
        None => DEFAULT_LIMIT,
        Some(value) => match value.as_f64() {
            Some(n) if n.fract() == 0.0 && n >= 1.0 && n <= MAX_LIMIT as f64 => n as u64,
            _ => {
                return Err(invalid(format!(
                    "limit must be an integer from 1 to {MAX_LIMIT}."
                )));
            }
        },
    };
    let query = required(&call, "query", r#"query is required, e.g. "issue"."#)?;
    let server = text(&call, "server", None)?;
    let summary = format!("Search MCP tools: {query}");
    let check = read_check("mcp.tools.search", server.as_deref(), summary.clone());
    Ok(ask(&call, vec![check], summary, move |agent, env| {
        Box::pin(async move {
            let tools = each_server(
                &agent,
                &env,
                "mcp.tools.search",
                server.as_deref(),
                Listing::Tools,
            )
            .await?;
            let ranked = rank(tools, &query);
            let limit = limit as usize;
            if ranked.len() > limit {
                let note = format!(
                    "Showing {limit} of {} matches for {} (limit {limit}, max {MAX_LIMIT}); narrow the query or pass server.",
                    ranked.len(),
                    Value::from(query.as_str())
                );
                env.change(|changes| changes.notes.push(note));
            }
            Ok(ranked.iter().take(limit).map(to_match).collect())
        })
    }))
}

pub(super) fn get(call: Call) -> Result<PreparedCall, SdkError> {
    let server = required(&call, "server", SERVER_REQUIRED)?;
    let tool = required(&call, "tool", "tool is required: a tool name.")?;
    let summary = format!("Get tool {server}/{tool}");
    let check = read_check("mcp.tools.get", Some(&server), summary.clone());
    Ok(ask(&call, vec![check], summary, move |agent, env| {
        Box::pin(async move {
            let tools = agent.list_tools(&server, &env.cancel).await?;
            if let Some(found) = tools.iter().find(|t| t["name"] == tool.as_str()) {
                return Ok(found.clone());
            }
            let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
            let names = if names.is_empty() {
                "none".to_string()
            } else {
                names.join(", ")
            };
            Err(SdkError::new(
                HostErrorCode::NotFound,
                format!(
                    "MCP server {} has no tool {}. Its tools: {names}.",
                    Value::from(server.as_str()),
                    Value::from(tool.as_str())
                ),
            ))
        })
    }))
}

static UNSAFE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}_.\-]+").expect("pattern"));

/// `github-create_issue`: a valid artifact base name.
fn artifact_base(parts: &[&str]) -> String {
    let joined = parts.join("-");
    let safe = UNSAFE.replace_all(&joined, "_");
    let safe = safe.trim_start_matches(['.', '_', '-']);
    match nerve_compat::utf16::truncate(safe, 100) {
        "" => "mcp".to_string(),
        base => base.to_string(),
    }
}

async fn save_binary(
    env: &RunEnv,
    base: &str,
    data: &str,
    mime: Option<&str>,
) -> Result<String, SdkError> {
    let extension = match mime.unwrap_or_default() {
        "image/png" => ".png",
        "image/jpeg" => ".jpg",
        "image/gif" => ".gif",
        "image/webp" => ".webp",
        "image/svg+xml" => ".svg",
        "application/pdf" => ".pdf",
        "application/json" => ".json",
        "text/plain" => ".txt",
        "text/markdown" => ".md",
        "text/csv" => ".csv",
        "audio/wav" => ".wav",
        "audio/mpeg" => ".mp3",
        _ => ".bin",
    };
    let name = artifacts::fresh_name(env, base, extension).await?;
    artifacts::write(env, &name, &nerve_compat::base64::decode(data)).await
}

/// What `tools.call` returns: the text blocks joined, binary content saved as artifacts.
async fn tool_result(env: &RunEnv, base: &str, result: &Value) -> Answer {
    let mut texts: Vec<String> = Vec::new();
    let mut files: Vec<String> = Vec::new();
    for block in result["content"].as_array().into_iter().flatten() {
        let kind = block["type"].as_str().unwrap_or_default();
        match kind {
            "text" if block["text"].is_string() => {
                texts.push(block["text"].as_str().unwrap_or_default().to_string());
            }
            "image" | "audio" if block["data"].is_string() => {
                let data = block["data"].as_str().unwrap_or_default();
                files.push(save_binary(env, base, data, block["mimeType"].as_str()).await?);
            }
            "resource" if block["resource"].is_object() => {
                let resource = &block["resource"];
                if let Some(text) = resource["text"].as_str() {
                    texts.push(text.to_string());
                } else if let Some(blob) = resource["blob"].as_str() {
                    let mime = resource["mimeType"].as_str();
                    files.push(save_binary(env, base, blob, mime).await?);
                }
            }
            "resource_link" if block["uri"].is_string() => {
                let uri = block["uri"].as_str().unwrap_or_default();
                let name = block["name"]
                    .as_str()
                    .map_or_else(String::new, |name| format!(" ({name})"));
                texts.push(format!(
                    "[resource {uri}{name}: read it with mcp.resources.get]"
                ));
            }
            _ => texts.push(format!("[{kind} content omitted]")),
        }
    }
    let mut value = json!({ "text": texts.join("\n") });
    if let Some(structured) = result.get("structuredContent") {
        value["structured"] = structured.clone();
    }
    if !files.is_empty() {
        value["files"] = files.into();
    }
    Ok(value)
}

pub(super) fn call_tool(call: Call) -> Result<PreparedCall, SdkError> {
    let args = match call.options.get("arguments").filter(|a| !a.is_null()) {
        None => Map::new(),
        Some(Value::Object(args)) => args.clone(),
        Some(_) => {
            return Err(invalid(
                "arguments must be an object matching the tool's input schema (see mcp.tools.get).",
            ));
        }
    };
    let server = required(&call, "server", SERVER_REQUIRED)?;
    let tool = required(
        &call,
        "tool",
        "tool is required: a tool name from mcp.tools.list(server).",
    )?;
    let check = operation(
        "mcp.tools.call",
        vec![format!("mcp:tool/{server}/{tool}")],
        MethodRisk::Destructive,
        format!("Call MCP tool {server}/{tool}"),
    );
    let resource = format!("MCP tool {server}/{tool}");
    Ok(ask(&call, vec![check], resource, move |agent, env| {
        Box::pin(async move {
            let result = agent.call_tool(&server, &tool, args, &env.cancel).await?;
            if result["isError"] == true {
                let message = result["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|block| block["type"] == "text")
                    .filter_map(|block| block["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                let message = if message.is_empty() {
                    "(no message)".to_string()
                } else {
                    message
                };
                return Err(SdkError::new(
                    HostErrorCode::ServerError,
                    format!("MCP tool {server}/{tool} reported an error: {message}"),
                ));
            }
            tool_result(&env, &artifact_base(&["mcp", &server, &tool]), &result).await
        })
    }))
}

pub(super) fn resource(call: Call) -> Result<PreparedCall, SdkError> {
    let server = required(&call, "server", SERVER_REQUIRED)?;
    let uri = required(
        &call,
        "uri",
        "uri is required: a resource uri from mcp.resources.list(server).",
    )?;
    let summary = format!("Read resource {uri} of {server}");
    let check = read_check("mcp.resources.get", Some(&server), summary.clone());
    Ok(ask(&call, vec![check], summary, move |agent, env| {
        Box::pin(async move {
            let contents = agent.read_resource(&server, &uri, &env.cancel).await?;
            let mut read = Vec::new();
            for entry in contents {
                let mut item = json!({ "uri": entry["uri"] });
                let mime = entry["mimeType"].as_str().filter(|m| !m.is_empty());
                if let Some(mime) = mime {
                    item["mimeType"] = mime.into();
                }
                if let Some(text) = entry["text"].as_str() {
                    item["text"] = text.into();
                } else if let Some(blob) = entry["blob"].as_str() {
                    let base = artifact_base(&["mcp", &server, "resource"]);
                    item["file"] = save_binary(&env, &base, blob, mime).await?.into();
                } else {
                    continue;
                }
                read.push(item);
            }
            Ok(read.into())
        })
    }))
}
