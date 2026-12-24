//! Provider credentials: the secret names, the per-provider leases, what the sidecar asks
//! for over the wire, and the envelope clients send keys in.

mod bridge;
mod envelope;
mod store;

pub use bridge::BridgeHost;
pub use envelope::{CredentialKey, EnvelopeError, PublicCredentialKey, SecretEnvelope};
pub use store::{CredentialStore, CredentialType, Lease};
