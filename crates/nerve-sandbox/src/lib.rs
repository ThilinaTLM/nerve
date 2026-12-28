//! The embedded QuickJS engine of scripts, extension code and predicates.
//!
//! JavaScript sees only ECMAScript built-ins plus what the caller binds. It has no
//! filesystem, network, timers or process access: the only way out is [`HostCalls`],
//! and the caller owns policy (which host methods exist, permissions and approvals).
//!
//! - [`run_script`]: one fresh runtime for one script.
//! - [`PersistentSandbox`]: a runtime that evaluates its preludes once and serves
//!   any number of invocations.
//! - [`predicate`]: a synchronous yes/no function without code generation.
//! - [`regex_replace`]: a model's regular expression under a time limit.
//! - [`strip_types`]: TypeScript type stripping as Node does it.
//!
//! No lock here is held across an `await` or while waiting for another crate.

mod host;
mod limited;
mod modules;
mod oneshot;
mod persistent;
pub mod predicate;
mod replace;
mod runtime;
mod script;
mod strip;

pub use host::HostCalls;
pub use modules::ModuleSources;
pub use replace::{Replaced, regex_replace};
pub use runtime::{
    InvocationError, InvocationStatus, PersistentOptions, PersistentSandbox, SandboxLimits,
    runtime_slots,
};
pub use script::{
    HostCallRecord, Prelude, ScriptError, ScriptLimits, ScriptOutcome, ScriptRequest, ScriptStatus,
    run_script,
};
pub use strip::{StripError, strip_types};

/// Scripts that run at once; a further [`run_script`] is refused.
pub const MAX_ACTIVE_SCRIPTS: usize = 4;
/// Persistent runtimes that may be open at once, counted apart from scripts.
pub const MAX_ACTIVE_RUNTIMES: usize = 16;
