//! Provider credentials: the secret names, the per-provider leases, what the sidecar asks
//! for over the wire, and the envelope clients send keys in.

mod bridge;
mod envelope;
mod providers;
mod store;

pub use bridge::BridgeHost;
pub use envelope::{CredentialKey, EnvelopeError, PublicCredentialKey, SecretEnvelope};
pub use providers::{
    CodexAccess, ProviderCredentials, ProviderError, ProviderMetadata, Transcription,
    TranscriptionResponse, chatgpt_account_id, env_var_name,
};
pub use store::{CredentialStore, CredentialType, Lease};
