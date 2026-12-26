//! One live connection to a server: the `rmcp` client over its transport, and the requests
//! with pi-mcp's timeouts, cancellation, pagination and error messages.

// Roots are deprecated in the protocol but the reference still offers one.
#![allow(deprecated)]

use super::config::Resolved;
use super::process::{Process, Stderr};
use rmcp::model::{
    CallToolRequest, CallToolRequestParams, CancelledNotificationParam, ClientConfig,
    ClientRequest, Implementation, ListResourcesRequest, ListRootsResult, ListToolsRequest,
    PaginatedRequestParams, ProtocolVersion, ReadResourceRequest, ReadResourceRequestParams, Root,
    RootsCapabilities, ServerResult,
};
use rmcp::service::{
    ClientInitializeError, ClientLifecycleMode, ClientServiceExt, NotificationContext, Peer,
    PeerRequestOptions, RequestContext, RunningService,
};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::common::client_side_sse::SseRetryPolicy;
use rmcp::transport::streamable_http_client::{
    StreamableHttpClientTransportConfig, StreamableHttpError,
};
use rmcp::{ClientHandler, RoleClient, ServiceError, ServiceExt};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

const MAX_LIST_PAGES: usize = 1_000;
const INVALID_PARAMS: i32 = -32602;

#[derive(Clone)]
pub(crate) struct Handler {
    version: String,
    /// The project directory of a stdio server.
    root: Option<String>,
    tools_changed: Arc<dyn Fn() + Send + Sync>,
}

impl Handler {
    pub fn new(
        version: &str,
        root: Option<&Path>,
        tools_changed: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        let root = root.and_then(|dir| url::Url::from_directory_path(dir).ok());
        Self {
            version: version.to_owned(),
            // `pathToFileURL` adds no trailing slash.
            root: root.map(|url| url.as_str().trim_end_matches('/').to_owned()),
            tools_changed,
        }
    }
}

impl ClientHandler for Handler {
    fn get_info(&self) -> ClientConfig {
        let mut info = ClientConfig::default().with_protocol_version(ProtocolVersion::V_2025_11_25);
        info.client_info = Implementation::new("nerve", self.version.clone());
        if self.root.is_some() {
            info.capabilities.roots = Some(RootsCapabilities::default());
        }
        info
    }

    async fn list_roots(
        &self,
        _: RequestContext<RoleClient>,
    ) -> Result<ListRootsResult, rmcp::ErrorData> {
        let roots = self
            .root
            .iter()
            .map(|uri| Root::new(uri).with_name("project"));
        Ok(ListRootsResult::new(roots.collect()))
    }

    async fn on_tool_list_changed(&self, _: NotificationContext<RoleClient>) {
        (self.tools_changed)();
    }
}

/// pi-mcp's delays: 1 s doubling to 30 s, 5 tries.
#[derive(Debug)]
struct Retry;

impl SseRetryPolicy for Retry {
    fn retry(&self, times: usize) -> Option<Duration> {
        (times < 5).then(|| Duration::from_secs(1 << times).min(Duration::from_secs(30)))
    }
}

/// How a request failed.
#[derive(Debug)]
pub(crate) enum Failure {
    /// The server answered with a JSON-RPC error.
    Server {
        code: i32,
        message: String,
    },
    Timeout(Duration),
    Aborted,
    /// The connection or the session is gone.
    Closed(String),
    Other(String),
}

impl Failure {
    pub fn message(&self) -> String {
        match self {
            Self::Server { message, .. } | Self::Closed(message) | Self::Other(message) => {
                message.clone()
            }
            Self::Timeout(time) => {
                format!("MCP request timed out after {}ms", time.as_millis())
            }
            Self::Aborted => "MCP request aborted".to_owned(),
        }
    }

    pub fn invalid_params(&self) -> bool {
        matches!(self, Self::Server { code, .. } if *code == INVALID_PARAMS)
    }
}

impl From<ServiceError> for Failure {
    fn from(error: ServiceError) -> Self {
        let closed = || Self::Closed("MCP connection closed".to_owned());
        match error {
            ServiceError::McpError(error) => Self::Server {
                code: error.code.0,
                message: error.message.into_owned(),
            },
            ServiceError::TransportClosed => closed(),
            ServiceError::Timeout { timeout } => Self::Timeout(timeout),
            ServiceError::Cancelled { .. } => Self::Aborted,
            ServiceError::TransportSend(error) => {
                let expired = matches!(
                    error
                        .error
                        .downcast_ref::<StreamableHttpError<reqwest::Error>>(),
                    Some(StreamableHttpError::SessionExpired)
                );
                if expired {
                    Self::Closed("MCP session expired".to_owned())
                } else {
                    Self::Other(transport_message(error.error.as_ref()))
                }
            }
            other => Self::Other(other.to_string()),
        }
    }
}

/// How much of an error body an HTTP failure quotes, in UTF-16 units.
const ERROR_BODY_UNITS: usize = 500;

fn quoted(body: &str) -> String {
    let body = body.trim();
    if body.encode_utf16().count() <= ERROR_BODY_UNITS {
        return body.to_owned();
    }
    let mut units = 0;
    let head = body.chars().take_while(|c| {
        units += c.len_utf16();
        units <= ERROR_BODY_UNITS - 3
    });
    format!("{}...", head.collect::<String>())
}

/// What a failed HTTP exchange says, as `pi-mcp` and `fetch` word it.
fn transport_message(error: &(dyn std::error::Error + Send + Sync + 'static)) -> String {
    let failed = |status: u16, body: &str| {
        let body = quoted(body);
        let colon = if body.is_empty() { "" } else { ": " };
        format!("MCP HTTP request failed with status {status}{colon}{body}")
    };
    match error.downcast_ref::<StreamableHttpError<reqwest::Error>>() {
        // `fetch` says `terminated` when the connection drops inside a body.
        Some(StreamableHttpError::Client(error)) if error.is_body() || error.is_decode() => {
            "terminated".to_owned()
        }
        Some(StreamableHttpError::Client(_)) => "fetch failed".to_owned(),
        Some(StreamableHttpError::HttpStatus(status)) => failed(status.status, ""),
        Some(StreamableHttpError::AuthRequired(_)) => {
            "MCP server requires authentication".to_owned()
        }
        // `HTTP 403 Forbidden: <body>`.
        Some(StreamableHttpError::UnexpectedServerResponse(text)) => {
            let parsed = text.strip_prefix("HTTP ").and_then(|rest| {
                let (status, body) = rest.split_once(": ")?;
                Some((status.split(' ').next()?.parse().ok()?, body))
            });
            match parsed {
                Some((401, _)) => "MCP server requires authentication".to_owned(),
                Some((status, body)) => failed(status, body),
                None => error.to_string(),
            }
        }
        _ => error.to_string(),
    }
}

fn start_message(error: &ClientInitializeError) -> String {
    match error {
        ClientInitializeError::JsonRpcError(error) => error.message.to_string(),
        ClientInitializeError::ConnectionClosed(_) => "MCP connection closed".to_owned(),
        ClientInitializeError::TransportError { error, .. } => {
            transport_message(error.error.as_ref())
        }
        other => other.to_string(),
    }
}

pub(crate) struct Live {
    service: RunningService<RoleClient, Handler>,
    process: Option<Process>,
}

impl Live {
    pub fn peer(&self) -> Peer<RoleClient> {
        self.service.peer().clone()
    }

    pub async fn close(self) {
        // Ends the transport, which closes a server's stdin and an HTTP session.
        if let Err(error) = self.service.cancel().await {
            tracing::debug!(%error, "an MCP client did not end cleanly");
        }
        if let Some(process) = self.process {
            process.close().await;
        }
    }
}

/// Starts or reaches the server and runs the handshake. `server/discover` is tried only
/// after `initialize` is rejected.
pub(crate) async fn open(
    resolved: &Resolved,
    handler: Handler,
    stderr: Stderr,
) -> Result<Live, String> {
    match resolved {
        Resolved::Stdio {
            command,
            args,
            env,
            cwd,
        } => {
            let spawn = || Process::spawn(command, args, env, cwd, stderr.clone());
            let (process, stdout, stdin) = spawn()?;
            match handler.clone().serve((stdout, stdin)).await {
                Ok(service) => Ok(Live {
                    service,
                    process: Some(process),
                }),
                Err(error) => {
                    process.close().await;
                    if !matches!(error, ClientInitializeError::JsonRpcError(_)) {
                        return Err(start_message(&error));
                    }
                    let (process, stdout, stdin) = spawn()?;
                    let discover = ClientLifecycleMode::Discover {
                        preferred_versions: vec![ProtocolVersion::V_2026_07_28],
                    };
                    match handler
                        .serve_with_lifecycle((stdout, stdin), discover)
                        .await
                    {
                        Ok(service) => Ok(Live {
                            service,
                            process: Some(process),
                        }),
                        Err(_) => {
                            process.close().await;
                            Err(start_message(&error))
                        }
                    }
                }
            }
        }
        Resolved::Http { url, headers } => {
            let transport = || http_transport(url, headers);
            match handler.clone().serve(transport()?).await {
                Ok(service) => Ok(Live {
                    service,
                    process: None,
                }),
                Err(error) => {
                    if !matches!(error, ClientInitializeError::JsonRpcError(_)) {
                        return Err(start_message(&error));
                    }
                    let discover = ClientLifecycleMode::Discover {
                        preferred_versions: vec![ProtocolVersion::V_2026_07_28],
                    };
                    match handler.serve_with_lifecycle(transport()?, discover).await {
                        Ok(service) => Ok(Live {
                            service,
                            process: None,
                        }),
                        Err(_) => Err(start_message(&error)),
                    }
                }
            }
        }
    }
}

fn http_transport(
    url: &str,
    headers: &[(String, String)],
) -> Result<StreamableHttpClientTransport<reqwest::Client>, String> {
    let mut config = StreamableHttpClientTransportConfig::with_uri(url.to_owned());
    for (name, value) in headers {
        let name = name
            .parse()
            .map_err(|_| format!("invalid header name \"{name}\""))?;
        let value = value
            .parse()
            .map_err(|_| "invalid header value".to_owned())?;
        config.custom_headers.insert(name, value);
    }
    config.reinit_on_expired_session = false;
    config.retry_config = Arc::new(Retry);
    // The proxy and certificate rules of the rest of Nerve.
    let client = nerve_net::client().map_err(|error| error.to_string())?;
    Ok(StreamableHttpClientTransport::with_client(client, config))
}

/// Sends one request and waits for it, at most `timeout`; `cancel` tells the server.
pub(crate) async fn request(
    peer: &Peer<RoleClient>,
    request: ClientRequest,
    timeout: Duration,
    cancel: &CancellationToken,
) -> Result<ServerResult, Failure> {
    if cancel.is_cancelled() {
        return Err(Failure::Aborted);
    }
    let options = PeerRequestOptions::with_timeout(timeout);
    let handle = peer.send_cancellable_request(request, options).await?;
    let id = handle.id.clone();
    tokio::select! {
        biased;
        () = cancel.cancelled() => {
            let params = CancelledNotificationParam::new(Some(id), Some("Request aborted".into()));
            // The connection may already be gone; then nothing has to be cancelled.
            let _ = peer.notify_cancelled(params).await;
            Err(Failure::Aborted)
        }
        response = handle.await_response() => Ok(response?),
    }
}

fn unexpected(method: &str) -> Failure {
    Failure::Other(format!("Invalid MCP {method} result"))
}

fn json(value: impl serde::Serialize) -> Result<Value, Failure> {
    serde_json::to_value(value).map_err(|error| Failure::Other(error.to_string()))
}

/// Every item of a paginated list.
#[expect(
    clippy::field_reassign_with_default,
    reason = "the request types are non-exhaustive"
)]
pub(crate) async fn list(
    peer: &Peer<RoleClient>,
    method: &'static str,
    timeout: Duration,
    cancel: &CancellationToken,
) -> Result<Vec<Value>, Failure> {
    let mut items = Vec::new();
    let mut cursors = HashSet::new();
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_LIST_PAGES {
        let params = cursor.take().map(|cursor| {
            let mut params = PaginatedRequestParams::default();
            params.cursor = Some(cursor);
            params
        });
        let next = if method == "tools/list" {
            let mut message = ListToolsRequest::default();
            message.params = params;
            let sent = ClientRequest::ListToolsRequest(message);
            match request(peer, sent, timeout, cancel).await? {
                ServerResult::ListToolsResult(page) => {
                    for tool in page.tools {
                        items.push(json(tool)?);
                    }
                    page.next_cursor
                }
                _ => return Err(unexpected(method)),
            }
        } else {
            let mut message = ListResourcesRequest::default();
            message.params = params;
            let sent = ClientRequest::ListResourcesRequest(message);
            match request(peer, sent, timeout, cancel).await? {
                ServerResult::ListResourcesResult(page) => {
                    for resource in page.resources {
                        items.push(json(resource)?);
                    }
                    page.next_cursor
                }
                _ => return Err(unexpected(method)),
            }
        };
        // Some servers end pagination with `""` instead of omitting the cursor.
        match next.filter(|next| !next.is_empty()) {
            None => return Ok(items),
            Some(next) => {
                if !cursors.insert(next.clone()) {
                    return Err(Failure::Other(format!(
                        "MCP {method} returned duplicate cursor: {next}"
                    )));
                }
                cursor = Some(next);
            }
        }
    }
    Err(Failure::Other(format!(
        "MCP {method} exceeded {MAX_LIST_PAGES} pages"
    )))
}

pub(crate) async fn call_tool(
    peer: &Peer<RoleClient>,
    tool: &str,
    args: Map<String, Value>,
    timeout: Duration,
    cancel: &CancellationToken,
) -> Result<Value, Failure> {
    let params = CallToolRequestParams::new(tool.to_owned()).with_arguments(args);
    let sent = ClientRequest::CallToolRequest(CallToolRequest::new(params));
    match request(peer, sent, timeout, cancel).await? {
        ServerResult::CallToolResult(result) => json(result),
        ServerResult::CustomResult(result) => Ok(result.0),
        _ => Err(unexpected("tools/call")),
    }
}

pub(crate) async fn read_resource(
    peer: &Peer<RoleClient>,
    uri: &str,
    timeout: Duration,
    cancel: &CancellationToken,
) -> Result<Vec<Value>, Failure> {
    let params = ReadResourceRequestParams::new(uri.to_owned());
    let sent = ClientRequest::ReadResourceRequest(ReadResourceRequest::new(params));
    match request(peer, sent, timeout, cancel).await? {
        ServerResult::ReadResourceResult(result) => result.contents.into_iter().map(json).collect(),
        _ => Err(unexpected("resources/read")),
    }
}
