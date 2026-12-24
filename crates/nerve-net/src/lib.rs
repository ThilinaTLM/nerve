//! Outgoing network access. `guard` decides which destinations an HTTP request made on
//! behalf of a tool, an extension or an account may reach.

pub mod guard;

pub use guard::{GuardError, Resolver, UrlGuard, is_non_public_address};
pub use url::Url;
