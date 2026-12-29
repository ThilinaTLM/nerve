//! The daemon's REST routes.
//!
//! Every function is async and can be awaited on any executor. Decoding a
//! large reply takes time on the awaiting thread, so await those from a
//! background task. How a request is sent differs per platform: `native.rs`
//! and `web.rs`.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Result, bail};
use base64::Engine as _;
use nerve_contracts::{ServerLifecycle, UpgradeReport, UpgradeReportList};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;

use crate::DaemonTarget;

#[cfg(not(target_family = "wasm"))]
pub(crate) mod native;
#[cfg(target_family = "wasm")]
pub(crate) mod web;

#[cfg(not(target_family = "wasm"))]
use native as platform;
#[cfg(target_family = "wasm")]
use web as platform;

/// The status of `GET /api/health` with the target's credential.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn health_status(target: &DaemonTarget, timeout: Duration) -> Result<u16> {
    let request = Request::new(Method::Get, "/health", timeout, "checking the daemon");
    Ok(native::send_blocking(target, request, None)?.status)
}

/// The daemon's version, from `GET /api/client-config`.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn daemon_version(target: &DaemonTarget, timeout: Duration) -> Result<String> {
    let request = Request::new(Method::Get, "/client-config", timeout, "reading the daemon");
    let reply = native::send_blocking(target, request, None)?;
    let body: serde_json::Value = serde_json::from_slice(&reply.body)?;
    match body["status"]["version"].as_str() {
        Some(version) => Ok(version.to_string()),
        None => bail!("the daemon did not say its version"),
    }
}

/// The daemon rejects attachments above this size (`ATTACHMENT_UPLOAD_MAX_BYTES`).
pub const ATTACHMENT_MAX_BYTES: usize = 20 * 1024 * 1024;

/// The daemon's project-upload limits (`FILESYSTEM_PROJECT_UPLOAD_MAX_*`).
pub const PROJECT_UPLOAD_MAX_FILES: usize = 500;
pub const PROJECT_UPLOAD_MAX_FILE_BYTES: u64 = 50 * 1024 * 1024;
pub const PROJECT_UPLOAD_MAX_TOTAL_BYTES: u64 = 128 * 1024 * 1024;

const PROJECT_UPLOAD_TIMEOUT: Duration = Duration::from_secs(600);
/// The largest attachment takes minutes over a phone's connection.
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(600);
const TRANSCRIBE_TIMEOUT: Duration = Duration::from_secs(180);

/// Called with `(bytes read, expected bytes)` as a reply's body arrives.
type Progress = Box<dyn FnMut(u64, Option<u64>) + Send>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

impl Method {
    fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Patch => "PATCH",
            Method::Delete => "DELETE",
        }
    }
}

/// One request to a daemon route. The platform adds the credentials.
struct Request {
    method: Method,
    /// Below `/api`.
    path: String,
    headers: Vec<(&'static str, String)>,
    body: Option<Vec<u8>>,
    timeout: Duration,
    /// What was being done, for the error when the daemon can't be reached.
    context: &'static str,
}

impl Request {
    fn new(
        method: Method,
        path: impl Into<String>,
        timeout: Duration,
        context: &'static str,
    ) -> Self {
        Self {
            method,
            path: path.into(),
            headers: Vec::new(),
            body: None,
            timeout,
            context,
        }
    }

    fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    fn json(self, body: Vec<u8>) -> Self {
        self.body("application/json", body)
    }

    fn body(mut self, content_type: impl Into<String>, body: Vec<u8>) -> Self {
        self.body = Some(body);
        self.header("content-type", content_type)
    }

    async fn send(self, target: &DaemonTarget) -> Result<Response> {
        platform::send(target, self, None).await
    }
}

struct Response {
    status: u16,
    /// Lowercase names.
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Response {
    fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, value)| value.as_str())
    }

    fn content_length(&self) -> Option<u64> {
        self.header("content-length")?.parse().ok()
    }

    fn text(&self) -> std::borrow::Cow<'_, str> {
        String::from_utf8_lossy(&self.body)
    }

    /// The reply itself, or its refusal as an [`HttpError`].
    fn success(self, fallback: &str) -> Result<Self> {
        if self.is_success() {
            Ok(self)
        } else {
            Err(HttpError::from_response(self.status, &self.text(), fallback).into())
        }
    }

    fn json<T: DeserializeOwned>(self, fallback: &str) -> Result<T> {
        Ok(serde_json::from_slice(&self.success(fallback)?.body)?)
    }

    fn bytes_and_type(self) -> (Vec<u8>, String) {
        let mime = self
            .header("content-type")
            .unwrap_or("application/octet-stream")
            .to_string();
        (self.body, mime)
    }
}

/// A non-success reply from a daemon route, with the structured error of its
/// `{ "error": { code, message } }` body (for example `PROJECT_ENTRY_EXISTS`).
/// Helpers return it inside `anyhow::Error`: `{e:#}` shows the message, and
/// `e.downcast_ref::<HttpError>()` gives the status and code.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct HttpError {
    pub status: u16,
    pub code: Option<String>,
    pub message: String,
}

impl HttpError {
    pub(crate) fn from_response(status: u16, body: &str, fallback: &str) -> Self {
        let (code, message) = parse_error_body(body);
        Self {
            status,
            code,
            message: message.unwrap_or_else(|| format!("{fallback} ({status})")),
        }
    }
}

/// Code and message of the daemon's `{ "error": { code, message } }` body.
fn parse_error_body(body: &str) -> (Option<String>, Option<String>) {
    #[derive(Deserialize)]
    struct Envelope {
        error: Option<Inner>,
    }
    #[derive(Deserialize)]
    struct Inner {
        code: Option<String>,
        message: Option<String>,
    }
    match serde_json::from_str::<Envelope>(body) {
        Ok(Envelope { error: Some(e) }) => (e.code, e.message),
        _ => (None, None),
    }
}

/// Stores `bytes` in the daemon's managed image/attachment directory
/// (`<home>/…/images`, mode 0600, on the daemon's machine) and returns the
/// absolute file path, which can be referenced in a prompt. `mime` decides the
/// extension for known image types; otherwise `name`'s extension is used.
/// Limit: [`ATTACHMENT_MAX_BYTES`].
pub async fn upload_attachment(
    target: &DaemonTarget,
    name: Option<&str>,
    mime: &str,
    bytes: &[u8],
) -> Result<PathBuf> {
    if bytes.len() > ATTACHMENT_MAX_BYTES {
        bail!("Attachments must be 20 MiB or smaller.");
    }
    let mut body = json!({
        "type": mime,
        "dataBase64": base64::engine::general_purpose::STANDARD.encode(bytes),
    });
    if let Some(name) = name {
        body["name"] = name.into();
    }
    #[derive(Deserialize)]
    struct Saved {
        path: String,
    }
    let saved: Saved = Request::new(
        Method::Post,
        "/filesystem/attachment",
        UPLOAD_TIMEOUT,
        "uploading attachment",
    )
    .json(body.to_string().into_bytes())
    .send(target)
    .await?
    .json("attachment upload failed")?;
    Ok(PathBuf::from(saved.path))
}

/// A file to upload into a project; `name` is relative to the target folder
/// and may contain `/` for subfolders.
pub struct ProjectUploadFile {
    pub name: String,
    pub data: Vec<u8>,
}

/// Writes files into the project folder `path` ("" is the root) on the
/// daemon's machine (`POST /api/filesystem/project/upload`). Without
/// `overwrite` an existing target fails the whole request; with it existing
/// files are replaced. Returns the project-relative paths written.
pub async fn upload_project_files(
    target: &DaemonTarget,
    project_id: &str,
    path: &str,
    files: &[ProjectUploadFile],
    overwrite: bool,
) -> Result<Vec<String>> {
    let boundary = format!("----nerve{}", uuid::Uuid::new_v4().simple());
    let mut parts = vec![
        Part::text("projectId", project_id),
        Part::text("path", path),
    ];
    if overwrite {
        parts.push(Part::text("overwrite", "true"));
    }
    parts.extend(
        files
            .iter()
            .map(|f| Part::file("files", &f.name, "application/octet-stream", &f.data)),
    );
    let body = multipart_body(&boundary, &parts);
    #[derive(Deserialize)]
    struct Uploaded {
        entries: Vec<Written>,
    }
    #[derive(Deserialize)]
    struct Written {
        path: String,
    }
    let uploaded: Uploaded = Request::new(
        Method::Post,
        "/filesystem/project/upload",
        PROJECT_UPLOAD_TIMEOUT,
        "uploading files",
    )
    .body(format!("multipart/form-data; boundary={boundary}"), body)
    .send(target)
    .await?
    .json("upload failed")?;
    Ok(uploaded.entries.into_iter().map(|e| e.path).collect())
}

const AUTH_TIMEOUT: Duration = Duration::from_secs(60);

/// One authenticated JSON request to an `/api` credential route.
async fn auth_json<T: DeserializeOwned>(
    target: &DaemonTarget,
    method: Method,
    path: impl Into<String>,
    body: Option<&serde_json::Value>,
) -> Result<T> {
    auth(target, method, path, body)
        .await?
        .json("request failed")
}

async fn auth(
    target: &DaemonTarget,
    method: Method,
    path: impl Into<String>,
    body: Option<&serde_json::Value>,
) -> Result<Response> {
    let mut request = Request::new(method, path, AUTH_TIMEOUT, "contacting the daemon");
    if let Some(body) = body {
        request = request.json(body.to_string().into_bytes());
    }
    request.send(target).await?.success("request failed")
}

/// One request to an `/api/access` route (devices, pairing codes, the access
/// log). `verb` is `GET`, `POST`, `PATCH` or `DELETE`; a refusal
/// is an [`HttpError`] with the route's error code.
pub async fn access_request(
    target: &DaemonTarget,
    verb: &str,
    path: &str,
    body: &serde_json::Value,
) -> Result<serde_json::Value> {
    let (method, body) = match verb {
        "GET" => (Method::Get, None),
        "POST" => (Method::Post, Some(body)),
        "PUT" => (Method::Put, Some(body)),
        "PATCH" => (Method::Patch, Some(body)),
        "DELETE" => (Method::Delete, None),
        _ => bail!("unsupported access request"),
    };
    auth_json(target, method, format!("/access{path}"), body).await
}

/// The address this computer reaches the daemon at.
pub fn daemon_origin(target: &DaemonTarget) -> Result<String> {
    platform::origin(target)
}

/// The key account secrets are encrypted with; new for each daemon process.
pub async fn get_credential_key(target: &DaemonTarget) -> Result<nerve_contracts::CredentialKey> {
    auth_json(target, Method::Get, "/auth/credential-key", None).await
}

async fn flow(
    target: &DaemonTarget,
    method: Method,
    path: String,
    body: Option<&serde_json::Value>,
) -> Result<serde_json::Value> {
    let mut reply: serde_json::Value = auth_json(target, method, path, body).await?;
    Ok(reply["flow"].take())
}

/// The state of one sign-in flow, as `OAuthFlowInfo`.
pub async fn get_sign_in_flow(target: &DaemonTarget, flow_id: &str) -> Result<serde_json::Value> {
    let path = format!("/auth/oauth/flows/{flow_id}");
    flow(target, Method::Get, path, None).await
}

/// Answers what a sign-in flow asks. The answer may be a secret: it is sent
/// and not kept.
pub async fn respond_sign_in_flow(
    target: &DaemonTarget,
    flow_id: &str,
    response: &serde_json::Value,
) -> Result<serde_json::Value> {
    let path = format!("/auth/oauth/flows/{flow_id}/respond");
    flow(target, Method::Post, path, Some(response)).await
}

pub async fn cancel_sign_in_flow(
    target: &DaemonTarget,
    flow_id: &str,
) -> Result<serde_json::Value> {
    let path = format!("/auth/oauth/flows/{flow_id}/cancel");
    flow(target, Method::Post, path, Some(&json!({}))).await
}

/// Starts a model provider's subscription sign-in; returns the flow.
pub async fn start_provider_sign_in(
    target: &DaemonTarget,
    provider: &str,
) -> Result<serde_json::Value> {
    let body = json!({ "provider": provider });
    flow(
        target,
        Method::Post,
        "/auth/oauth/flows".into(),
        Some(&body),
    )
    .await
}

/// Stores a provider's API key, already encrypted for this daemon.
pub async fn set_provider_api_key(
    target: &DaemonTarget,
    provider: &str,
    envelope: &serde_json::Value,
) -> Result<()> {
    let body = json!({ "provider": provider, "encryptedApiKey": envelope });
    auth(target, Method::Put, "/provider-keys", Some(&body))
        .await
        .map(drop)
}

/// Forgets a provider's stored key or subscription sign-in.
pub async fn delete_provider_credential(target: &DaemonTarget, provider: &str) -> Result<()> {
    let provider: String = provider
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect();
    let path = format!("/auth/providers/{provider}");
    auth(target, Method::Delete, path, None).await.map(drop)
}

const ASSET_TIMEOUT: Duration = Duration::from_secs(30);

/// Fetches a stored asset (`GET /api/assets/{id}`, as the web app does for
/// images in tool results) and returns its bytes and content type.
pub async fn get_asset(target: &DaemonTarget, asset_id: &str) -> Result<(Vec<u8>, String)> {
    let path = format!("/assets/{asset_id}");
    Ok(
        Request::new(Method::Get, path, ASSET_TIMEOUT, "fetching asset")
            .send(target)
            .await?
            .success("asset request failed")?
            .bytes_and_type(),
    )
}

/// Fetches a project's icon (`GET /api/projects/{id}/icon?v=2`): its bytes
/// and content type, or `None` when the project has no icon (404).
pub async fn get_project_icon(
    target: &DaemonTarget,
    project_id: &str,
) -> Result<Option<(Vec<u8>, String)>> {
    let path = format!("/projects/{project_id}/icon?v=2");
    let response = Request::new(Method::Get, path, ASSET_TIMEOUT, "fetching project icon")
        .send(target)
        .await?;
    if response.status == 404 {
        return Ok(None);
    }
    let response = response.success("project icon request failed")?;
    Ok(Some(response.bytes_and_type()))
}

const STATUS_TIMEOUT: Duration = Duration::from_secs(10);

/// The daemon's status (`GET /api/client-config`'s `status`, as the web app
/// reads it at startup): version, start time, storage and index health.
pub async fn get_status(target: &DaemonTarget) -> Result<nerve_contracts::StatusResponse> {
    #[derive(Deserialize)]
    struct ClientConfig {
        status: nerve_contracts::StatusResponse,
    }
    let config: ClientConfig = Request::new(
        Method::Get,
        "/client-config",
        STATUS_TIMEOUT,
        "fetching daemon status",
    )
    .send(target)
    .await?
    .json("daemon status request failed")?;
    Ok(config.status)
}

const LIFECYCLE_TIMEOUT: Duration = Duration::from_secs(2);

/// The server's lifecycle (`GET /api/lifecycle`). It answers before storage is
/// ready, so a client can show startup and upgrade progress and a failed
/// upgrade; it fails while no daemon answers.
pub async fn get_lifecycle(target: &DaemonTarget) -> Result<ServerLifecycle> {
    Request::new(
        Method::Get,
        "/lifecycle",
        LIFECYCLE_TIMEOUT,
        "fetching the server lifecycle",
    )
    .send(target)
    .await?
    .json("lifecycle request failed")
}

/// Retries a failed, retryable startup, first setting aside the failure's
/// `discardable` items named in `discard`. Returns the lifecycle after it.
pub async fn retry_lifecycle(target: &DaemonTarget, discard: &[String]) -> Result<ServerLifecycle> {
    let body = if discard.is_empty() {
        json!({})
    } else {
        json!({ "discardIds": discard })
    };
    Request::new(
        Method::Post,
        "/lifecycle/retry",
        LIFECYCLE_TIMEOUT,
        "retrying startup",
    )
    .json(serde_json::to_vec(&body)?)
    .send(target)
    .await?
    .json("retry failed")
}

/// Restores the data from before a failed upgrade
/// (`failure.rollback_available`). The server then stays failed until it quits.
pub async fn rollback_lifecycle(target: &DaemonTarget) -> Result<ServerLifecycle> {
    Request::new(
        Method::Post,
        "/lifecycle/rollback",
        LIFECYCLE_TIMEOUT,
        "restoring the previous data",
    )
    .send(target)
    .await?
    .json("restoring the previous data failed")
}

/// The reports of finished storage upgrades that were not dismissed.
pub async fn get_upgrade_reports(target: &DaemonTarget) -> Result<Vec<UpgradeReport>> {
    let list: UpgradeReportList = Request::new(
        Method::Get,
        "/storage/upgrade-reports",
        STATUS_TIMEOUT,
        "fetching the upgrade reports",
    )
    .send(target)
    .await?
    .json("upgrade reports failed")?;
    Ok(list.reports)
}

/// Dismisses the report of one upgrade step for every client.
pub async fn dismiss_upgrade_report(target: &DaemonTarget, step: &str) -> Result<()> {
    Request::new(
        Method::Post,
        format!("/storage/upgrade-reports/{step}/dismiss"),
        STATUS_TIMEOUT,
        "dismissing the upgrade report",
    )
    .json(b"{}".to_vec())
    .send(target)
    .await?
    .success("dismissing the upgrade report failed")
    .map(drop)
}

/// The settings files that are invalid (`GET /api/settings/health`).
pub async fn get_settings_health(target: &DaemonTarget) -> Result<nerve_contracts::SettingsHealth> {
    Request::new(
        Method::Get,
        "/settings/health",
        STATUS_TIMEOUT,
        "fetching settings health",
    )
    .send(target)
    .await?
    .json("settings health failed")
}

/// Reloads an invalid settings file, or resets it to defaults
/// (`POST /api/settings/health/resolve`); returns what is still invalid.
pub async fn resolve_settings_health(
    target: &DaemonTarget,
    id: &str,
    reset: bool,
) -> Result<nerve_contracts::SettingsHealth> {
    let body = json!({ "id": id, "action": if reset { "reset" } else { "reload" } });
    Request::new(
        Method::Post,
        "/settings/health/resolve",
        STATUS_TIMEOUT,
        "repairing settings",
    )
    .json(body.to_string().into_bytes())
    .send(target)
    .await?
    .json("settings health failed")
}

// ---------- project files ----------

const FILE_TIMEOUT: Duration = Duration::from_secs(30);
/// Media reads can be large (a PDF, a video chunk over a slow link).
const MEDIA_TIMEOUT: Duration = Duration::from_secs(900);

/// Percent-encodes a query value.
fn encode_query(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Reads a text file or types a media file (`GET /api/filesystem/file`).
/// `query.line` asks for the window around that line when the file is
/// truncated.
pub async fn file_content(
    target: &DaemonTarget,
    query: &nerve_contracts::FilesystemFileQuery,
) -> Result<nerve_contracts::FilesystemFileResponse> {
    let mut path = format!(
        "/filesystem/file?projectId={}&path={}",
        encode_query(&query.project_id),
        encode_query(&query.path)
    );
    if let Some(line) = query.line {
        path.push_str(&format!("&line={line}"));
    }
    Request::new(Method::Get, path, FILE_TIMEOUT, "reading file")
        .send(target)
        .await?
        .json("reading the file failed")
}

/// Puts an HTML file in the server's sandboxed preview
/// (`POST /api/filesystem/html-preview`); the reply holds the page to open.
pub async fn create_html_preview(
    target: &DaemonTarget,
    request: &nerve_contracts::HtmlPreviewCreateRequest,
) -> Result<nerve_contracts::HtmlPreviewCreateResponse> {
    let call = Request::new(
        Method::Post,
        "/filesystem/html-preview",
        FILE_TIMEOUT,
        "creating the HTML preview",
    );
    call.json(serde_json::to_vec(request)?)
        .send(target)
        .await?
        .json("creating the HTML preview failed")
}

/// Ends a preview made by [`create_html_preview`].
pub async fn revoke_html_preview(target: &DaemonTarget, id: &str) -> Result<()> {
    let path = format!("/filesystem/html-preview/{}", encode_query(id));
    Request::new(
        Method::Delete,
        path,
        FILE_TIMEOUT,
        "closing the HTML preview",
    )
    .send(target)
    .await?
    .success("closing the HTML preview failed")
    .map(drop)
}

/// The stored application logs matching `query`, oldest first
/// (`GET /api/logs`).
pub async fn application_logs(
    target: &DaemonTarget,
    query: &nerve_contracts::ApplicationLogQuery,
) -> Result<nerve_contracts::ApplicationLogQueryResponse> {
    let fields = serde_json::to_value(query)?;
    let params: Vec<String> = fields
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(key, value)| {
            let value = match value {
                serde_json::Value::String(text) => text.clone(),
                serde_json::Value::Null => return None,
                other => other.to_string(),
            };
            (!value.is_empty()).then(|| format!("{key}={}", encode_query(&value)))
        })
        .collect();
    let mut path = "/logs".to_string();
    if !params.is_empty() {
        path = format!("{path}?{}", params.join("&"));
    }
    Request::new(Method::Get, path, FILE_TIMEOUT, "reading logs")
        .send(target)
        .await?
        .json("reading the logs failed")
}

/// Adds this client's records to the server's application log
/// (`POST /api/logs/client`, at most 50).
pub async fn submit_client_logs(
    target: &DaemonTarget,
    request: &nerve_contracts::ClientApplicationLogRequest,
) -> Result<()> {
    Request::new(Method::Post, "/logs/client", FILE_TIMEOUT, "sending logs")
        .json(serde_json::to_vec(request)?)
        .send(target)
        .await?
        .success("sending logs failed")
        .map(drop)
}

/// Why a save failed.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    /// 409 `FILE_REVISION_CONFLICT`: the file changed on disk since
    /// `expected_revision`.
    #[error("{0}")]
    Conflict(HttpError),
    #[error("{0:#}")]
    Failed(anyhow::Error),
}

/// Writes a text file if it still has `expected_revision`
/// (`PUT /api/filesystem/file`); the reply is the file as saved.
pub async fn save_file(
    target: &DaemonTarget,
    request: &nerve_contracts::FilesystemFileSaveRequest,
) -> Result<nerve_contracts::FilesystemFileResponse, SaveError> {
    let body = serde_json::to_vec(request).map_err(|e| SaveError::Failed(e.into()))?;
    let response = Request::new(Method::Put, "/filesystem/file", FILE_TIMEOUT, "saving file")
        .json(body)
        .send(target)
        .await
        .map_err(SaveError::Failed)?;
    if response.status == 409 {
        return Err(SaveError::Conflict(HttpError::from_response(
            response.status,
            &response.text(),
            "The file changed on disk",
        )));
    }
    response
        .json("saving the file failed")
        .map_err(SaveError::Failed)
}

/// An inclusive byte range of a media file (`Range: bytes=start-end`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    /// `None` reads to the end of the file.
    pub end: Option<u64>,
}

impl ByteRange {
    fn header(self) -> String {
        match self.end {
            Some(end) => format!("bytes={}-{end}", self.start),
            None => format!("bytes={}-", self.start),
        }
    }
}

/// What to ask of `GET /api/filesystem/media`.
#[derive(Clone, Debug, Default)]
pub struct MediaRequest {
    pub range: Option<ByteRange>,
    /// The `ETag` of a copy already held: an unchanged file answers
    /// `not_modified`.
    pub if_none_match: Option<String>,
}

/// A reply of `GET /api/filesystem/media`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaResponse {
    /// 200, 206 or 304.
    pub status: u16,
    pub not_modified: bool,
    /// Empty for 304.
    pub bytes: Vec<u8>,
    pub content_type: Option<String>,
    pub etag: Option<String>,
    /// The whole file's size: from `Content-Range`, else `Content-Length`.
    pub total_size: Option<u64>,
    /// The range this reply holds, from `Content-Range` (`None` for a
    /// whole-file reply).
    pub range: Option<ByteRange>,
}

/// Reads a project media file (`GET /api/filesystem/media`), reporting
/// `(bytes read, expected bytes)` to `on_progress` as the body arrives.
/// Supports `Range` and `If-None-Match`.
pub async fn media(
    target: &DaemonTarget,
    project_id: &str,
    path: &str,
    request: &MediaRequest,
    on_progress: impl FnMut(u64, Option<u64>) + Send + 'static,
) -> Result<MediaResponse> {
    let call = media_call(project_id, path, request);
    let response = platform::send(target, call, Some(Box::new(on_progress))).await?;
    media_response(response, request)
}

fn media_call(project_id: &str, path: &str, request: &MediaRequest) -> Request {
    let query = format!(
        "/filesystem/media?projectId={}&path={}",
        encode_query(project_id),
        encode_query(path)
    );
    let mut call = Request::new(Method::Get, query, MEDIA_TIMEOUT, "reading media");
    if let Some(range) = request.range {
        call = call.header("range", range.header());
    }
    if let Some(etag) = &request.if_none_match {
        call = call.header("if-none-match", etag);
    }
    call
}

fn media_response(response: Response, request: &MediaRequest) -> Result<MediaResponse> {
    let etag = response.header("etag").map(str::to_string);
    let content_type = response.header("content-type").map(str::to_string);
    if response.status == 304 {
        return Ok(MediaResponse {
            status: response.status,
            not_modified: true,
            etag: etag.or_else(|| request.if_none_match.clone()),
            content_type,
            ..Default::default()
        });
    }
    let response = response.success("reading the file failed")?;
    let (range, total_size) = match response
        .header("content-range")
        .and_then(parse_content_range)
    {
        Some((range, total)) => (Some(range), total),
        None => (None, response.content_length()),
    };
    Ok(MediaResponse {
        status: response.status,
        not_modified: false,
        bytes: response.body,
        content_type,
        etag,
        total_size,
        range,
    })
}

/// Reads one byte range of a project media file, for streaming (audio and
/// video relays read the file in ranges). Blocks: the relays read from their
/// own threads, which exist on the desktop only.
#[cfg(not(target_family = "wasm"))]
pub fn media_range(
    target: &DaemonTarget,
    project_id: &str,
    path: &str,
    range: ByteRange,
) -> Result<MediaResponse> {
    let request = MediaRequest {
        range: Some(range),
        if_none_match: None,
    };
    let call = media_call(project_id, path, &request);
    media_response(native::send_blocking(target, call, None)?, &request)
}

/// `bytes 0-99/1234` → (0..=99, Some(1234)).
fn parse_content_range(value: &str) -> Option<(ByteRange, Option<u64>)> {
    let rest = value.trim().strip_prefix("bytes ")?;
    let (span, total) = rest.split_once('/')?;
    let (start, end) = span.split_once('-')?;
    Some((
        ByteRange {
            start: start.parse().ok()?,
            end: Some(end.parse().ok()?),
        },
        total.parse().ok(),
    ))
}

/// A failed transcription: the daemon's error `code` (for example
/// `DICTATION_DISABLED`, `DICTATION_NOT_READY`, `DICTATION_ENGINE_FAILED`,
/// `DICTATION_BUSY`) when it replied, plus a user-presentable message.
#[derive(Debug, Clone, thiserror::Error)]
#[error("{message}")]
pub struct TranscriptionError {
    pub status: Option<u16>,
    pub code: Option<String>,
    pub message: String,
}

impl TranscriptionError {
    fn transport(message: impl Into<String>) -> Self {
        Self {
            status: None,
            code: None,
            message: message.into(),
        }
    }

    fn from_response(status: u16, body: &str) -> Self {
        let (code, message) = parse_error_body(body);
        let message = message
            .or_else(|| Some(body.trim().to_string()).filter(|b| !b.is_empty() && b.len() < 300))
            .unwrap_or_else(|| "Transcription failed.".to_string());
        Self {
            status: Some(status),
            code,
            message,
        }
    }

    pub fn is_busy(&self) -> bool {
        self.code.as_deref() == Some("DICTATION_BUSY")
    }

    /// The recording held no words.
    pub fn is_empty_transcript(&self) -> bool {
        self.code.as_deref() == Some("EMPTY_TRANSCRIPTION")
    }
}

/// Transcribes a 16 kHz mono 16-bit PCM WAV (what the web recorder sends).
/// `duration` is the recording length (the daemon caps it at 8 minutes).
pub async fn transcribe(
    target: &DaemonTarget,
    wav: Vec<u8>,
    duration: Duration,
) -> Result<String, TranscriptionError> {
    let boundary = format!("----nerve{}", uuid::Uuid::new_v4().simple());
    let duration_ms = duration.as_millis().max(1).to_string();
    let body = multipart_body(
        &boundary,
        &[
            Part::text("durationMs", &duration_ms),
            Part::file("file", "composer-recording.wav", "audio/wav", &wav),
        ],
    );
    let response = Request::new(
        Method::Post,
        "/transcription/audio",
        TRANSCRIBE_TIMEOUT,
        "Transcription request failed",
    )
    .body(format!("multipart/form-data; boundary={boundary}"), body)
    .send(target)
    .await
    .map_err(|e| TranscriptionError::transport(format!("{e:#}")))?;
    if !response.is_success() {
        return Err(TranscriptionError::from_response(
            response.status,
            &response.text(),
        ));
    }
    #[derive(Deserialize)]
    struct Transcript {
        text: String,
    }
    serde_json::from_slice::<Transcript>(&response.body)
        .map(|t| t.text)
        .map_err(|_| TranscriptionError::transport("Unexpected transcription response."))
}

struct Part<'a> {
    name: &'a str,
    filename: Option<&'a str>,
    content_type: Option<&'a str>,
    data: &'a [u8],
}

impl<'a> Part<'a> {
    fn text(name: &'a str, value: &'a str) -> Self {
        Self {
            name,
            filename: None,
            content_type: None,
            data: value.as_bytes(),
        }
    }

    fn file(name: &'a str, filename: &'a str, content_type: &'a str, data: &'a [u8]) -> Self {
        Self {
            name,
            filename: Some(filename),
            content_type: Some(content_type),
            data,
        }
    }
}

fn multipart_body(boundary: &str, parts: &[Part]) -> Vec<u8> {
    let mut out = Vec::new();
    for part in parts {
        out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        out.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{}\"", part.name).as_bytes(),
        );
        if let Some(filename) = part.filename {
            let filename = filename
                .replace('"', "%22")
                .replace('\r', "%0D")
                .replace('\n', "%0A");
            out.extend_from_slice(format!("; filename=\"{filename}\"").as_bytes());
        }
        out.extend_from_slice(b"\r\n");
        if let Some(content_type) = part.content_type {
            out.extend_from_slice(format!("Content-Type: {content_type}\r\n").as_bytes());
        }
        out.extend_from_slice(b"\r\n");
        out.extend_from_slice(part.data);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    out
}

#[cfg(test)]
#[path = "tests/http.rs"]
mod tests;
