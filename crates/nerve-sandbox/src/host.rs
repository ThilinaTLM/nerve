//! The only way out of a sandbox.

use std::future::Future;
use std::task::{Context, Waker};

use async_trait::async_trait;
use tokio::runtime::Handle;

/// Runs a host call's future up to its first suspension before returning, then
/// leaves the rest to the runtime. Called as the calls arrive, so whatever a call
/// does before it suspends (numbering, limits, the start of its permission check)
/// happens in the order the script made the calls.
pub(crate) fn begin(handle: &Handle, call: impl Future<Output = ()> + Send + 'static) {
    let mut call = Box::pin(call);
    let _runtime = handle.enter();
    // The spawned task polls again with its own waker, so no wake-up is lost.
    let mut context = Context::from_waker(Waker::noop());
    if call.as_mut().poll(&mut context).is_pending() {
        handle.spawn(call);
    }
}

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
