//! Blocking HTTP helpers for the daemon's loopback REST routes.
//!
//! Call these from a background executor: they block the calling thread.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use base64::Engine as _;
use serde::Deserialize;
use serde_json::json;

use crate::DaemonTarget;

/// The daemon rejects attachments above this size (`ATTACHMENT_UPLOAD_MAX_BYTES`).
pub const ATTACHMENT_MAX_BYTES: usize = 20 * 1024 * 1024;

/// The daemon's project-upload limits (`FILESYSTEM_PROJECT_UPLOAD_MAX_*`).
pub const PROJECT_UPLOAD_MAX_FILES: usize = 500;
pub const PROJECT_UPLOAD_MAX_FILE_BYTES: u64 = 50 * 1024 * 1024;
pub const PROJECT_UPLOAD_MAX_TOTAL_BYTES: u64 = 128 * 1024 * 1024;

const PROJECT_UPLOAD_TIMEOUT: Duration = Duration::from_secs(600);
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(60);
const TRANSCRIBE_TIMEOUT: Duration = Duration::from_secs(180);

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .build()
        .into()
}

fn url(target: &DaemonTarget, path: &str) -> Result<String> {
    let port = target.read_daemon_file()?.port;
    Ok(format!("http://127.0.0.1:{port}/api{path}"))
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
pub fn upload_attachment(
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
    let token = target.read_token()?;
    let mut response = agent(UPLOAD_TIMEOUT)
        .post(url(target, "/filesystem/attachment")?)
        .header("authorization", format!("Bearer {token}"))
        .content_type("application/json")
        .send(body.to_string().as_bytes())
        .context("uploading attachment")?;
    let status = response.status();
    let text = response.body_mut().read_to_string()?;
    if !status.is_success() {
        return Err(
            HttpError::from_response(status.as_u16(), &text, "attachment upload failed").into(),
        );
    }
    #[derive(Deserialize)]
    struct Saved {
        path: String,
    }
    Ok(PathBuf::from(serde_json::from_str::<Saved>(&text)?.path))
}

/// A file to upload into a project; `name` is relative to the target folder
/// and may contain `/` for subfolders.
pub struct ProjectUploadFile {
    pub name: String,
    pub data: Vec<u8>,
}

/// Writes files into the project folder `path` ("" is the root) on the
/// daemon's machine (`POST /api/filesystem/project/upload`). Nothing is
/// overwritten: an existing target fails the whole request. Returns the
/// project-relative paths written.
pub fn upload_project_files(
    target: &DaemonTarget,
    project_id: &str,
    path: &str,
    files: &[ProjectUploadFile],
) -> Result<Vec<String>> {
    let token = target.read_token()?;
    let boundary = format!("----nerve{}", uuid::Uuid::new_v4().simple());
    let mut parts = vec![
        Part::text("projectId", project_id),
        Part::text("path", path),
    ];
    parts.extend(
        files
            .iter()
            .map(|f| Part::file("files", &f.name, "application/octet-stream", &f.data)),
    );
    let body = multipart_body(&boundary, &parts);
    let mut response = agent(PROJECT_UPLOAD_TIMEOUT)
        .post(url(target, "/filesystem/project/upload")?)
        .header("authorization", format!("Bearer {token}"))
        .content_type(format!("multipart/form-data; boundary={boundary}"))
        .send(&body[..])
        .context("uploading files")?;
    let status = response.status();
    let text = response.body_mut().read_to_string()?;
    if !status.is_success() {
        return Err(HttpError::from_response(status.as_u16(), &text, "upload failed").into());
    }
    #[derive(Deserialize)]
    struct Uploaded {
        entries: Vec<Written>,
    }
    #[derive(Deserialize)]
    struct Written {
        path: String,
    }
    Ok(serde_json::from_str::<Uploaded>(&text)?
        .entries
        .into_iter()
        .map(|e| e.path)
        .collect())
}

const ASSET_TIMEOUT: Duration = Duration::from_secs(30);

/// Fetches a stored asset (`GET /api/assets/{id}`, as the web app does for
/// images in tool results) and returns its bytes and content type.
pub fn get_asset(target: &DaemonTarget, asset_id: &str) -> Result<(Vec<u8>, String)> {
    let token = target.read_token()?;
    let mut response = agent(ASSET_TIMEOUT)
        .get(url(target, &format!("/assets/{asset_id}"))?)
        .header("authorization", format!("Bearer {token}"))
        .call()
        .context("fetching asset")?;
    let status = response.status();
    if !status.is_success() {
        bail!("asset request failed ({status})");
    }
    let mime = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_string();
    let bytes = response.body_mut().read_to_vec()?;
    Ok((bytes, mime))
}

/// Fetches a project's icon (`GET /api/projects/{id}/icon?v=2`): its bytes
/// and content type, or `None` when the project has no icon (404).
pub fn get_project_icon(
    target: &DaemonTarget,
    project_id: &str,
) -> Result<Option<(Vec<u8>, String)>> {
    let token = target.read_token()?;
    let mut response = agent(ASSET_TIMEOUT)
        .get(url(target, &format!("/projects/{project_id}/icon?v=2"))?)
        .header("authorization", format!("Bearer {token}"))
        .call()
        .context("fetching project icon")?;
    let status = response.status();
    if status.as_u16() == 404 {
        return Ok(None);
    }
    if !status.is_success() {
        bail!("project icon request failed ({status})");
    }
    let mime = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_string();
    Ok(Some((response.body_mut().read_to_vec()?, mime)))
}

const STATUS_TIMEOUT: Duration = Duration::from_secs(10);

/// The daemon's status (`GET /api/client-config`'s `status`, as the web app
/// reads it at startup): version, start time, storage and index health.
pub fn get_status(target: &DaemonTarget) -> Result<nerve_contracts::StatusResponse> {
    #[derive(Deserialize)]
    struct ClientConfig {
        status: nerve_contracts::StatusResponse,
    }
    let token = target.read_token()?;
    let mut response = agent(STATUS_TIMEOUT)
        .get(url(target, "/client-config")?)
        .header("authorization", format!("Bearer {token}"))
        .call()
        .context("fetching daemon status")?;
    let status = response.status();
    if !status.is_success() {
        bail!("daemon status request failed ({status})");
    }
    let text = response.body_mut().read_to_string()?;
    Ok(serde_json::from_str::<ClientConfig>(&text)?.status)
}

const LIFECYCLE_TIMEOUT: Duration = Duration::from_secs(2);

/// The server's lifecycle (`GET /api/lifecycle`, contracts
/// `ServerLifecycle`): it answers before storage is ready, so a client can
/// show startup and upgrade progress, and a failed upgrade.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lifecycle {
    pub state: LifecycleState,
    /// One line, e.g. "Upgrading local storage".
    pub message: String,
    pub progress: Option<LifecycleProgress>,
    pub failure: Option<LifecycleFailure>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LifecycleState {
    Starting,
    Upgrading,
    Ready,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LifecycleProgress {
    /// The current phase, e.g. "Importing conversations".
    pub label: String,
    pub done: Option<f64>,
    pub total: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LifecycleFailure {
    pub message: String,
    pub retryable: bool,
    pub report_path: Option<String>,
}

/// The server's lifecycle; fails while no daemon answers.
pub fn get_lifecycle(target: &DaemonTarget) -> Result<Lifecycle> {
    let token = target.read_token()?;
    let mut response = agent(LIFECYCLE_TIMEOUT)
        .get(url(target, "/lifecycle")?)
        .header("authorization", format!("Bearer {token}"))
        .call()
        .context("fetching the server lifecycle")?;
    let status = response.status();
    if !status.is_success() {
        bail!("lifecycle request failed ({status})");
    }
    let text = response.body_mut().read_to_string()?;
    Ok(serde_json::from_str(&text)?)
}

/// Retries a failed, retryable startup (`POST /api/lifecycle/retry`).
pub fn retry_lifecycle(target: &DaemonTarget) -> Result<()> {
    let token = target.read_token()?;
    let mut response = agent(LIFECYCLE_TIMEOUT)
        .post(url(target, "/lifecycle/retry")?)
        .header("authorization", format!("Bearer {token}"))
        .content_type("application/json")
        .send(&b"{}"[..])
        .context("retrying startup")?;
    let status = response.status();
    if !status.is_success() {
        let text = response.body_mut().read_to_string().unwrap_or_default();
        return Err(HttpError::from_response(status.as_u16(), &text, "retry failed").into());
    }
    Ok(())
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
}

/// Transcribes a 16 kHz mono 16-bit PCM WAV (what the web recorder sends).
/// `duration` is the recording length (the daemon caps it at 8 minutes).
pub fn transcribe(
    target: &DaemonTarget,
    wav: Vec<u8>,
    duration: Duration,
) -> Result<String, TranscriptionError> {
    let token = target
        .read_token()
        .map_err(|e| TranscriptionError::transport(format!("{e:#}")))?;
    let url = url(target, "/transcription/audio")
        .map_err(|e| TranscriptionError::transport(format!("{e:#}")))?;
    let boundary = format!("----nerve{}", uuid::Uuid::new_v4().simple());
    let duration_ms = duration.as_millis().max(1).to_string();
    let body = multipart_body(
        &boundary,
        &[
            Part::text("durationMs", &duration_ms),
            Part::file("file", "composer-recording.wav", "audio/wav", &wav),
        ],
    );
    let mut response = agent(TRANSCRIBE_TIMEOUT)
        .post(url)
        .header("authorization", format!("Bearer {token}"))
        .content_type(format!("multipart/form-data; boundary={boundary}"))
        .send(&body[..])
        .map_err(|e| TranscriptionError::transport(format!("Transcription request failed: {e}")))?;
    let status = response.status();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|e| TranscriptionError::transport(format!("Transcription failed: {e}")))?;
    if !status.is_success() {
        return Err(TranscriptionError::from_response(status.as_u16(), &text));
    }
    #[derive(Deserialize)]
    struct Transcript {
        text: String,
    }
    serde_json::from_str::<Transcript>(&text)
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
