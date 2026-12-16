//! Nerve's wire and domain contracts for Rust clients.
//!
//! `generated.rs` is produced from the zod schemas in `packages/contracts`;
//! never edit it by hand. To regenerate after a contracts change:
//!
//! ```sh
//! pnpm --filter @nervekit/contracts schema:native-client
//! cd packages/desktop-gpui && cargo run -p nerve-codegen
//! ```

mod generated;

pub use generated::*;

use serde::{Serialize, de::DeserializeOwned};

/// A protocol operation: its method name and its params/result types.
pub trait Operation {
    const METHOD: &'static str;
    type Params: Serialize;
    type Result: DeserializeOwned;
}

/// A notification payload carried in `event.notify`.
pub trait Notice: DeserializeOwned {
    const TYPE: &'static str;
}
