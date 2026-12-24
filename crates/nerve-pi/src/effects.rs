//! What must happen elsewhere after a credential or account changes. `nerve-server`
//! implements it (`docs/proposals/rust-migration/couplings.md`). Each method returns when
//! the immediate effects are done; client notices follow it.

use crate::ports::PortFuture;

pub trait AccountEffects: Send + Sync {
    /// An API key was set or deleted, or a sign-out.
    fn provider_credentials_changed<'a>(&'a self, provider: &'a str) -> PortFuture<'a, ()>;
    /// A sign-in is saved and the dynamic catalogs are refreshed.
    fn provider_signed_in<'a>(&'a self, provider: &'a str) -> PortFuture<'a, ()>;
}
