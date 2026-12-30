//! Streams between a Nerve server and its paired apps over iroh: QUIC between two
//! public keys, directly when the networks allow it and through a relay otherwise.
//! Both ends prove their key, and only they can read the traffic.
//!
//! Each stream carries one HTTP/1.1 connection. Who may open one is the server's
//! decision ([`Listener::serve`]); what a request may do is decided above, by the
//! same credentials as on every other connection.
//!
//! On Android iroh reads the DNS servers through the Java context that
//! `android-activity` publishes before the app starts.

mod client;
mod server;

pub use client::{Link, OpenError};
pub use server::{Listener, ServeError};

use std::pin::Pin;
use std::str::FromStr;
use std::task::{Context, Poll};

use iroh::endpoint::{RecvStream, SendStream, VarInt};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

const ALPN: &[u8] = b"nerve/http/1";
const SCHEME: &str = "iroh://";
/// The close code of a server that does not know the app's key.
const NOT_PAIRED: VarInt = VarInt::from_u32(1);

/// A server's address, `iroh://<public key>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Address(iroh::EndpointId);

#[derive(Debug, thiserror::Error)]
#[error("This is not a valid iroh:// address.")]
pub struct InvalidAddress;

impl Address {
    /// Whether `text` names an iroh server rather than a web address.
    pub fn is(text: &str) -> bool {
        text.get(..SCHEME.len())
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case(SCHEME))
    }
}

impl FromStr for Address {
    type Err = InvalidAddress;

    /// Ignores a path, query and fragment, as the origin of a URL does.
    fn from_str(text: &str) -> Result<Self, InvalidAddress> {
        if !Self::is(text) {
            return Err(InvalidAddress);
        }
        let key = text[SCHEME.len()..].split(['/', '?', '#']).next();
        let key = key.unwrap_or_default().to_ascii_lowercase();
        key.parse().map(Address).map_err(|_| InvalidAddress)
    }
}

impl std::fmt::Display for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{SCHEME}{}", self.0)
    }
}

/// A private key, which names one end. Whoever has it can pose as that end.
#[derive(Clone)]
pub struct SecretKey(iroh::SecretKey);

impl SecretKey {
    pub fn generate() -> Self {
        Self(iroh::SecretKey::generate())
    }

    /// To store it; `parse` reads it back.
    pub fn to_hex(&self) -> String {
        let bytes = self.0.to_bytes();
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    pub fn parse(text: &str) -> Option<Self> {
        text.trim().parse().map(Self).ok()
    }

    /// The address others reach this key at.
    pub fn address(&self) -> Address {
        Address(self.0.public())
    }
}

/// One stream, both ways. Dropping it ends it.
#[derive(Debug)]
pub struct Stream {
    send: SendStream,
    recv: RecvStream,
}

impl AsyncRead for Stream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        AsyncRead::poll_read(Pin::new(&mut self.recv), cx, buf)
    }
}

impl AsyncWrite for Stream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        AsyncWrite::poll_write(Pin::new(&mut self.send), cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        AsyncWrite::poll_flush(Pin::new(&mut self.send), cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        AsyncWrite::poll_shutdown(Pin::new(&mut self.send), cx)
    }
}

/// No relay and no lookup: tests stay on this machine.
#[cfg(any(test, feature = "testing"))]
fn local() -> iroh::endpoint::Builder {
    use iroh::endpoint::{RelayMode, presets};
    iroh::Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled)
}

#[cfg(test)]
#[path = "tests/lib.rs"]
mod tests;
