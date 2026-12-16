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
        let (_, message) = parse_error_body(&text);
        bail!(
            "{}",
            message.unwrap_or_else(|| format!("attachment upload failed ({status})"))
        );
    }
    #[derive(Deserialize)]
    struct Saved {
        path: String,
    }
    Ok(PathBuf::from(serde_json::from_str::<Saved>(&text)?.path))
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
mod tests {
    use super::*;

    #[test]
    fn multipart_layout() {
        let body = multipart_body(
            "B",
            &[
                Part::text("durationMs", "1500"),
                Part::file("file", "a.wav", "audio/wav", b"RIFF"),
            ],
        );
        let text = String::from_utf8(body).unwrap();
        assert_eq!(
            text,
            "--B\r\nContent-Disposition: form-data; name=\"durationMs\"\r\n\r\n1500\r\n\
             --B\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.wav\"\r\n\
             Content-Type: audio/wav\r\n\r\nRIFF\r\n--B--\r\n"
        );
    }

    #[test]
    fn parses_daemon_errors() {
        let e = TranscriptionError::from_response(
            503,
            r#"{"error":{"code":"DICTATION_NOT_READY","message":"Model is loading."}}"#,
        );
        assert_eq!(e.code.as_deref(), Some("DICTATION_NOT_READY"));
        assert_eq!(e.message, "Model is loading.");
        let e = TranscriptionError::from_response(502, "");
        assert_eq!(e.message, "Transcription failed.");
        assert!(
            TranscriptionError::from_response(429, r#"{"error":{"code":"DICTATION_BUSY"}}"#)
                .is_busy()
        );
    }
}
