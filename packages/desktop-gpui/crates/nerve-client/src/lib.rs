//! A native client for the Nerve daemon's conversation channel
//! (`/ws/conversations`, Nerve Protocol v1).
//!
//! The connection runs on its own Tokio thread. The public API is
//! executor-agnostic (`futures` channels), so a GPUI app can await requests
//! and read events from its own tasks.

mod connection;
mod credentials;
mod daemon;
mod discovery;
mod envelope;
mod http;
mod speech;
mod supervisor;

pub use connection::{Channel, Client, ClientError, ClientEvent, StreamCursor, StreamEvent};
pub use credentials::encrypt_secret;
pub use daemon::{Daemon, DaemonLaunch, checkout_server_main, ensure_daemon};
pub use discovery::{DaemonTarget, default_home};
pub use http::{
    ATTACHMENT_MAX_BYTES, ByteRange, HttpError, Lifecycle, LifecycleFailure, LifecycleProgress,
    LifecycleState, MediaRequest, MediaResponse, PROJECT_UPLOAD_MAX_FILE_BYTES,
    PROJECT_UPLOAD_MAX_FILES, PROJECT_UPLOAD_MAX_TOTAL_BYTES, ProjectUploadFile, SaveError,
    TranscriptionError, access_request, cancel_sign_in_flow, daemon_origin,
    delete_provider_credential, file_content, get_asset, get_credential_key, get_lifecycle,
    get_project_icon, get_settings_health, get_sign_in_flow, get_status, media, media_range,
    resolve_settings_health, respond_sign_in_flow, retry_lifecycle, save_file,
    set_provider_api_key, start_provider_sign_in, transcribe, upload_attachment,
    upload_project_files,
};
pub use nerve_contracts as contracts;
pub use speech::{SPEECH_TEXT_MAX_CHARS, SpeechChunk, synthesize};
pub use supervisor::{DaemonState, MAX_RESTART_ATTEMPTS, Supervisor};

/// Generates a prefixed id like the web app's `createId` (`conv_…`, `input_…`).
pub fn create_id(prefix: &str) -> String {
    format!("{prefix}_{}", uuid::Uuid::new_v4().simple())
}

/// Stream id of a conversation's durable event log.
pub fn conversation_stream(conversation_id: &str) -> String {
    format!("conv/{conversation_id}")
}
