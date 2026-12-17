//! Nerve's wire and domain contracts for Rust clients.
//!
//! The types are generated at build time from the zod schemas in
//! `packages/contracts` (see `build.rs`), so a contracts change is picked up
//! by the next `cargo build`. Building needs Node and `pnpm install` at the
//! repository root.

#[allow(clippy::all, unused, irrefutable_let_patterns)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/generated.rs"));
}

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
