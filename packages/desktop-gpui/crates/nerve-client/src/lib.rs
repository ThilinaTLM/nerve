//! A native client for the Nerve daemon's conversation channel
//! (`/ws/conversations`, Nerve Protocol v1).
//!
//! The connection runs on its own Tokio thread. The public API is
//! executor-agnostic (`futures` channels), so a GPUI app can await requests
//! and read events from its own tasks.

mod connection;
mod daemon;
mod discovery;
mod envelope;
mod http;

pub use connection::{Channel, Client, ClientError, ClientEvent, StreamCursor, StreamEvent};
pub use daemon::{Daemon, DaemonLaunch, OwnedDaemon, checkout_server_main, ensure_daemon};
pub use discovery::{DaemonTarget, default_home};
pub use http::{
    ATTACHMENT_MAX_BYTES, TranscriptionError, get_asset, get_project_icon, get_status, transcribe,
    upload_attachment,
};
pub use nerve_contracts as contracts;

/// Generates a prefixed id like the web app's `createId` (`conv_…`, `input_…`).
pub fn create_id(prefix: &str) -> String {
    format!("{prefix}_{}", uuid::Uuid::new_v4().simple())
}

/// Stream id of a conversation's durable event log.
pub fn conversation_stream(conversation_id: &str) -> String {
    format!("conv/{conversation_id}")
}
