//! Protocol v1, transport neutral.
//!
//! The default features hold what clients and server share: the codec, the
//! message envelope, ids and the client state machine. The `server` feature adds the session, the
//! request dispatcher and the ports services use: [`ports::NoticeSink`],
//! [`ports::OperationRegistry`] and [`ports::StreamSource`].

// `ErrorData` is the wire type of a refusal; boxing it would only move the cost.
#![allow(clippy::result_large_err)]

pub mod client;
pub mod codec;
pub mod envelope;
pub mod ids;

#[cfg(feature = "server")]
pub mod delivery;
#[cfg(feature = "server")]
pub mod dispatch;
#[cfg(feature = "server")]
pub mod fakes;
#[cfg(feature = "server")]
pub mod ports;
#[cfg(feature = "server")]
pub mod server;

/// Required of both peers.
pub const STREAM_SUBSCRIPTION_CAPABILITY: &str = "stream.subscription.v1";
/// Close reason of a session that must reload its state (close code 1013).
pub const RESYNC_REQUIRED_CLOSE_REASON: &str = "resync_required";
