//! The implementations of the runtime's own SDK namespaces.

pub(crate) mod artifacts;
mod configuration;
mod edits;
mod extensions;
mod files;
mod image;
mod launch_wait;
mod launches;
mod mcp;
mod mcp_search;
pub mod ports;
mod text_edits;
mod web;

use crate::quick::{
    DirectCheck, EditDetail, Handler, HostErrorCode, NestedCheck, OperationCheck, PreparedCall,
    RunEnv, SdkError, parse_options,
};
use crate::script::MethodRisk;
use async_trait::async_trait;
use futures::future::BoxFuture;
use nerve_net::{NetworkSettings, UrlGuard};
use nerve_tools::compat_js::{HtmlHost, PolicyHost};
use nerve_tools::exec::FileQueue;
use serde_json::{Map, Value};
use std::io::ErrorKind;
use std::path::Path;
use std::sync::Arc;

/// What `web.fetch` needs; the same as the `web_fetch` tool's.
#[derive(Clone)]
pub struct WebServices {
    pub guard: UrlGuard,
    pub network: NetworkSettings,
    pub html: HtmlHost,
    pub allow_private_network: bool,
}

/// What the server shares with the runtime methods. Use the same `files` queue as the
/// file tools, so that changes to one file never overlap.
#[derive(Clone)]
pub struct RuntimeServices {
    pub files: FileQueue,
    /// Runs the diff library.
    pub libraries: PolicyHost,
    pub web: WebServices,
}

/// The handlers for [`crate::quick::Registry::new`].
pub fn handlers(services: RuntimeServices) -> impl FnMut(&str) -> Option<Arc<dyn Handler>> {
    let services = Arc::new(services);
    move |name| {
        let method = Method::named(name)?;
        Some(Arc::new(RuntimeMethod {
            method,
            services: services.clone(),
        }) as Arc<dyn Handler>)
    }
}

macro_rules! methods {
    ($($variant:ident = $name:literal, $bare:expr, [$($option:literal),*];)*) => {
        #[derive(Clone, Copy)]
        enum Method { $($variant),* }

        impl Method {
            fn named(name: &str) -> Option<Self> {
                match name { $($name => Some(Self::$variant),)* _ => None }
            }

            fn parse(self, args: &[Value]) -> Result<Map<String, Value>, SdkError> {
                match self {
                    $(Self::$variant => parse_options($name, args, $bare, &[$($option),*]),)*
                }
            }
        }
    };
}

methods! {
    FilesList = "files.list", Some("glob"), ["glob", "path", "limit"];
    FilesSearch = "files.search", Some("pattern"),
        ["pattern", "literal", "ignoreCase", "glob", "path", "limit"];
    FilesRead = "files.read", Some("path"), ["path", "as"];
    FilesWrite = "files.write", None, ["path", "data"];
    FilesEdit = "files.edit", None,
        ["edits", "path", "glob", "dryRun", "transform", "stage", "contents"];
    ArtifactsList = "artifacts.list", None, [];
    ArtifactsRead = "artifacts.read", Some("name"), ["name", "as"];
    ArtifactsWrite = "artifacts.write", None, ["name", "data"];
    ArtifactsEdit = "artifacts.edit", None, ["name", "edits", "dryRun"];
    ImageInfo = "image.info", None, ["file", "ops"];
    ImageSave = "image.save", None, ["file", "ops", "name"];
    WebFetch = "web.fetch", Some("url"), ["url", "as", "name"];
    ConfigurationDescribe = "configuration.describe", None, [];
    ConfigurationList = "configuration.list", None, ["kind", "scope", "state"];
    ConfigurationTools = "configuration.tools.list", None, [];
    ConfigurationExplain = "configuration.explain", None, ["tool", "args"];
    ConfigurationCheck = "configuration.check", Some("scope"), ["scope"];
    ConfigurationReload = "configuration.reload", Some("scope"), ["scope"];
    ExtensionsReload = "extensions.reload", Some("id"), ["id"];
    ExtensionsStatus = "extensions.status", Some("id"), ["id"];
    LaunchesList = "launches.list", None, [];
    LaunchesStart = "launches.start", Some("name"), ["name", "runId", "waitFor", "timeout"];
    LaunchesRestart = "launches.restart", Some("name"), ["name", "runId", "waitFor", "timeout"];
    LaunchesStop = "launches.stop", Some("name"), ["name", "runId"];
    LaunchesLogs = "launches.logs", Some("name"),
        ["name", "runId", "offset", "lines", "waitFor", "timeout"];
    LaunchesCreate = "launches.create", None,
        ["label", "command", "cwd", "port", "runPolicy", "folder", "before"];
    LaunchesUpdate = "launches.update", None,
        ["name", "label", "command", "cwd", "port", "runPolicy"];
    LaunchesRemove = "launches.remove", Some("name"), ["name"];
    LaunchesFolder = "launches.folders.create", None, ["label", "folder", "before"];
    LaunchesMove = "launches.move", None, ["name", "folder", "before"];
    McpServers = "mcp.servers.list", None, [];
    McpTools = "mcp.tools.list", Some("server"), ["server"];
    McpSearch = "mcp.tools.search", Some("query"), ["query", "server", "limit"];
    McpGet = "mcp.tools.get", None, ["server", "tool"];
    McpCall = "mcp.tools.call", None, ["server", "tool", "arguments"];
    McpResources = "mcp.resources.list", Some("server"), ["server"];
    McpResource = "mcp.resources.get", None, ["server", "uri"];
}

struct RuntimeMethod {
    method: Method,
    services: Arc<RuntimeServices>,
}

/// What every method gets.
struct Call {
    options: Map<String, Value>,
    env: Arc<RunEnv>,
    services: Arc<RuntimeServices>,
}

#[async_trait]
impl Handler for RuntimeMethod {
    async fn prepare(&self, args: Vec<Value>, env: &Arc<RunEnv>) -> Result<PreparedCall, SdkError> {
        let call = Call {
            options: self.method.parse(&args)?,
            env: env.clone(),
            services: self.services.clone(),
        };
        match self.method {
            Method::FilesList => files::list(call),
            Method::FilesSearch => files::search(call),
            Method::FilesRead => files::read(call),
            Method::FilesWrite => files::write(call),
            Method::FilesEdit => files::edit(call).await,
            Method::ArtifactsList => Ok(artifacts::list_method(call)),
            Method::ArtifactsRead => artifacts::read_method(call),
            Method::ArtifactsWrite => artifacts::write_method(call),
            Method::ArtifactsEdit => artifacts::edit_method(call),
            Method::ImageInfo => image::info(call),
            Method::ImageSave => image::save(call),
            Method::WebFetch => web::fetch(call),
            Method::ConfigurationDescribe => configuration::describe(call),
            Method::ConfigurationList => configuration::list(call),
            Method::ConfigurationTools => configuration::tools(call),
            Method::ConfigurationExplain => configuration::explain(call),
            Method::ConfigurationCheck => configuration::check(call),
            Method::ConfigurationReload => configuration::reload(call),
            Method::ExtensionsReload => extensions::reload(call),
            Method::ExtensionsStatus => extensions::status(call),
            Method::LaunchesList => launches::list(call),
            Method::LaunchesStart => launches::start(call, false).await,
            Method::LaunchesRestart => launches::start(call, true).await,
            Method::LaunchesStop => launches::stop(call).await,
            Method::LaunchesLogs => launches::logs(call),
            Method::LaunchesCreate => launches::create(call),
            Method::LaunchesUpdate => launches::update(call),
            Method::LaunchesRemove => launches::remove(call),
            Method::LaunchesFolder => launches::create_folder(call),
            Method::LaunchesMove => launches::move_entry(call),
            Method::McpServers => mcp::servers(call),
            Method::McpTools => mcp::tools(call),
            Method::McpSearch => mcp::search(call),
            Method::McpGet => mcp::get(call),
            Method::McpCall => mcp::call_tool(call),
            Method::McpResources => mcp::resources(call),
            Method::McpResource => mcp::resource(call),
        }
    }
}

type Run = BoxFuture<'static, Result<Value, SdkError>>;

fn prepared(checks: Vec<NestedCheck>, resource: impl Into<String>, run: Run) -> PreparedCall {
    PreparedCall {
        checks,
        resource: resource.into(),
        run,
        edit: EditDetail::default(),
    }
}

fn direct(tool: &str, args: Value, summary: impl Into<String>) -> NestedCheck {
    NestedCheck::Direct(DirectCheck {
        tool_name: tool.to_string(),
        args,
        summary: summary.into(),
    })
}

/// A check of the method itself as an operation on `targets`.
fn operation(name: &str, targets: Vec<String>, risk: MethodRisk, summary: String) -> NestedCheck {
    NestedCheck::Operation(OperationCheck {
        operation: name.to_string(),
        targets,
        risk,
        summary,
    })
}

/// The port a namespace needs; `what` completes "This run cannot …".
fn port<T: ?Sized>(port: &Option<Arc<T>>, what: &str) -> Result<Arc<T>, SdkError> {
    port.clone()
        .ok_or_else(|| SdkError::new(HostErrorCode::Forbidden, format!("This run cannot {what}.")))
}

/// A wrong value in the arguments.
fn invalid(message: impl Into<String>) -> SdkError {
    SdkError::argument(message)
}

/// A failure of the work itself.
fn failed(message: impl Into<String>) -> SdkError {
    SdkError::new(HostErrorCode::BadRequest, message)
}

fn not_found(message: impl Into<String>) -> SdkError {
    SdkError::new(HostErrorCode::NotFound, message)
}

fn conflict(message: impl Into<String>) -> SdkError {
    SdkError::new(HostErrorCode::Conflict, message)
}

/// A file-system failure with the file named as the script knows it, never its host path.
fn io_failed(error: &std::io::Error, shown: &str) -> SdkError {
    let (code, text) = match error.kind() {
        ErrorKind::NotFound => (HostErrorCode::NotFound, "not found"),
        ErrorKind::PermissionDenied => (HostErrorCode::BadRequest, "permission denied"),
        ErrorKind::IsADirectory => (HostErrorCode::BadRequest, "is a directory"),
        ErrorKind::NotADirectory => (HostErrorCode::BadRequest, "not a directory"),
        ErrorKind::AlreadyExists => (HostErrorCode::BadRequest, "already exists"),
        ErrorKind::StorageFull => (HostErrorCode::BadRequest, "no space left on device"),
        _ => return failed(error.to_string()),
    };
    SdkError::new(code, format!("{text}: {shown}"))
}

/// A workspace path relative to `cwd` when inside it, absolute otherwise.
fn shown_path(cwd: &Path, path: &Path) -> String {
    match path.strip_prefix(cwd) {
        Ok(inside) if !inside.as_os_str().is_empty() => inside
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/"),
        _ => path.to_string_lossy().into_owned(),
    }
}

/// Bytes as the prelude reads them back: a `Uint8Array`.
fn bytes_value(bytes: &[u8]) -> Value {
    serde_json::json!({ "encoding": "base64", "data": nerve_compat::base64::encode(bytes) })
}

/// The `as` option of the two `read` methods.
fn read_as(options: &Map<String, Value>) -> Result<bool, SdkError> {
    match options.get("as") {
        None | Some(Value::Null) => Ok(false),
        Some(Value::String(s)) if s == "text" => Ok(false),
        Some(Value::String(s)) if s == "bytes" => Ok(true),
        _ => Err(invalid(r#"as must be "text" or "bytes"."#)),
    }
}

fn content_value(bytes: &[u8], as_bytes: bool) -> Value {
    if as_bytes {
        bytes_value(bytes)
    } else {
        Value::String(String::from_utf8_lossy(bytes).into_owned())
    }
}

/// `data` as the prelude sends it: `{ text }` or `{ base64 }`.
fn payload_bytes(data: Option<&Value>) -> Result<Vec<u8>, SdkError> {
    let field = |key| data.and_then(|d| d.get(key)).and_then(Value::as_str);
    let bytes = if let Some(text) = field("text") {
        text.as_bytes().to_vec()
    } else if let Some(text) = field("base64") {
        nerve_compat::base64::decode(text)
    } else {
        return Err(invalid("data must be a string, Uint8Array or ArrayBuffer."));
    };
    if bytes.len() as u64 > artifacts::MAX_FILE_BYTES {
        return Err(invalid(format!(
            "data is {} bytes; the limit is {}.",
            bytes.len(),
            artifacts::MAX_FILE_BYTES
        )));
    }
    Ok(bytes)
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
