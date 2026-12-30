//! Nerve's wire and domain contracts: the source of truth for Protocol v1 and the
//! shapes the server stores.
//!
//! The types in `domains/`, `operations.rs`, `events.rs` and `defaults.rs` were
//! generated once from the Zod schemas of `packages/contracts` and are now
//! maintained by hand. Names follow the schema; types that the GPUI client knew
//! under the name of an operation or a property path keep it as an alias.
//!
//! - `ApiError`, `ids`, `paths` and `routing` are written by hand.
//! - Plain serde reads leniently: unknown fields are ignored and no limit is
//!   checked. Clients use it.
//! - `#[contract(..)]` records each schema constraint. [`decode`] applies them
//!   server's `decode` will enforce it.
//! - An absent optional field is `None`. A field that may be absent or `null` is
//!   `Option<Option<T>>`: `None` is absent, `Some(None)` is `null`.

// The server's one-of variants differ widely in size, as the schemas do.
#![allow(clippy::large_enum_variant)]

pub mod badge;
mod checks;
mod error;
mod guard;
pub mod ids;
pub mod lifecycle;
#[macro_use]
mod macros;
mod meta;
pub mod paths;
mod routing;
pub mod shape;
pub mod speech_stream;
mod values;
pub use error::*;
pub use guard::check_public;
pub use meta::*;
pub use routing::*;
pub use shape::{Contract, Issue, Issues, decode, normalize};
pub use values::*;
pub(crate) use values::{default_value, num, presence};

mod domains;
pub use domains::*;

mod defaults;
mod events;
pub use events::*;
mod catalog;
pub use catalog::*;
