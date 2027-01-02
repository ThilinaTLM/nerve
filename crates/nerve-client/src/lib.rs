//! A native client for the Nerve daemon's conversation channel
//! (`/ws/conversations`, Nerve Protocol v1).
//!
//! Builds for the desktop and for browsers (`wasm32-unknown-unknown`); the
//! parts that own a daemon process or block a thread are desktop only. The
//! public API is executor-agnostic (`futures` channels), so a GPUI app can
//! await requests and read events from its own tasks.

mod connection;
mod credentials;
#[cfg(not(target_family = "wasm"))]
mod daemon;
mod daemon_state;
mod discovery;
mod http;
#[cfg(not(target_family = "wasm"))]
mod login_path;
#[cfg(not(target_family = "wasm"))]
mod proxy;
#[cfg(not(target_family = "wasm"))]
pub mod releases;
#[cfg(not(target_family = "wasm"))]
mod remote;
#[cfg_attr(target_family = "wasm", allow(dead_code))] // decoded only by `synthesize`
mod speech;
#[cfg(not(target_family = "wasm"))]
mod supervisor;
mod version;
#[cfg(target_family = "wasm")]
mod web;

#[cfg(target_family = "wasm")]
pub use connection::sleep;
pub use connection::{Channel, Client, ClientError, ClientEvent, StreamCursor, StreamEvent};
pub use credentials::encrypt_secret;
#[cfg(not(target_family = "wasm"))]
pub use daemon::{Daemon, DaemonLaunch, ensure_daemon};
#[cfg(target_family = "wasm")]
pub use daemon_state::Supervisor;
pub use daemon_state::{DaemonState, MAX_RESTART_ATTEMPTS};
pub use discovery::DaemonTarget;
#[cfg(not(target_family = "wasm"))]
pub use discovery::default_home;
#[cfg(not(target_family = "wasm"))]
pub use http::media_range;
pub use http::{
    ATTACHMENT_MAX_BYTES, ByteRange, HttpError, MediaRequest, MediaResponse,
    PROJECT_UPLOAD_MAX_FILE_BYTES, PROJECT_UPLOAD_MAX_FILES, PROJECT_UPLOAD_MAX_TOTAL_BYTES,
    ProjectUploadFile, SaveError, TranscriptionError, access_request, cancel_sign_in_flow,
    create_html_preview, daemon_origin, delete_provider_credential, dismiss_upgrade_report,
    file_content, get_asset, get_badge, get_credential_key, get_lifecycle, get_project_icon,
    get_settings_health, get_sign_in_flow, get_status, get_upgrade_reports, media,
    resolve_settings_health, respond_sign_in_flow, retry_lifecycle, revoke_html_preview,
    rollback_lifecycle, save_file, set_provider_api_key, start_provider_sign_in, transcribe,
    upload_attachment, upload_project_files,
};
pub use nerve_contracts as contracts;
#[cfg(not(target_family = "wasm"))]
pub use remote::{CredentialStore, RemoteServer, connect_remote, normalize_remote_url};
pub use speech::synthesize;
pub use speech::{SPEECH_TEXT_MAX_CHARS, SpeechChunk};
#[cfg(not(target_family = "wasm"))]
pub use supervisor::Supervisor;
pub use version::{VERSION, WrongVersion, accepts_version};

/// Generates a prefixed id like the web app's `createId` (`conv_…`, `input_…`).
pub fn create_id(prefix: &str) -> String {
    format!("{prefix}_{}", uuid::Uuid::new_v4().simple())
}

/// Stream id of a conversation's durable event log.
pub fn conversation_stream(conversation_id: &str) -> String {
    format!("conv/{conversation_id}")
}

#[cfg(test)]
#[path = "tests/support.rs"]
mod test_support;
