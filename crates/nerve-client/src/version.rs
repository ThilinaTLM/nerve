//! The client and the daemon must be the same Nerve version: they share the
//! contracts of one build, and there is no compatibility between versions.

/// This client's Nerve version: the workspace version, which a release writes.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Whether this client can use a daemon of `version`.
/// `NERVE_GPUI_ANY_VERSION=1` accepts every one, for development.
pub fn accepts_version(version: &str) -> bool {
    version == VERSION || std::env::var_os("NERVE_GPUI_ANY_VERSION").is_some()
}

/// Why the client does not connect to a daemon of another version.
#[derive(Debug, thiserror::Error)]
#[error("the daemon is Nerve {server}, this client is {VERSION}")]
pub struct WrongVersion {
    pub server: String,
}

/// The text of [`WrongVersion`].
pub(crate) fn refusal(version: &str) -> String {
    let server = version.to_string();
    WrongVersion { server }.to_string()
}
