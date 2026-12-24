//! The only way out of a sandbox.

use async_trait::async_trait;

/// Answers `host.call(method, args)`. Policy belongs to the implementation.
#[async_trait]
pub trait HostCalls: Send + Sync + 'static {
    /// The JSON result, or the message the script's promise rejects with.
    /// `invocation` is the persistent invocation the call belongs to, 0 in a one-shot script.
    ///
    /// A started call is not aborted when the script ends; only its answer is dropped.
    async fn call(
        &self,
        invocation: u32,
        method: String,
        args_json: String,
    ) -> Result<String, String>;
}
