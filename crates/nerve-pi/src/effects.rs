//! What must happen elsewhere after a credential or account changes. `nerve-server`
//! implements it (`docs/proposals/rust-migration/couplings.md`). Each method returns when
//! all "now" effects have happened; the client notice is published after it.

use crate::ports::PortFuture;

/// Whose token was refreshed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialOwner<'a> {
    Provider(&'a str),
    /// An account id.
    Account(&'a str),
}

pub trait AccountEffects: Send + Sync {
    /// An API key was set or deleted, or a sign-out.
    fn provider_credentials_changed<'a>(&'a self, provider: &'a str) -> PortFuture<'a, ()>;
    /// A sign-in is saved and the dynamic catalogs are refreshed.
    fn provider_signed_in<'a>(&'a self, provider: &'a str) -> PortFuture<'a, ()>;
    /// A custom provider or model was saved or deleted here.
    fn provider_catalog_changed<'a>(&'a self, provider: &'a str) -> PortFuture<'a, ()>;
    /// Save, move, duplicate, clear, delete, a finished sign-in, or a refresh sweep that
    /// left the account `needs_sign_in` or `failed`. Its health result is already forgotten.
    fn account_changed<'a>(&'a self, kind: &'a str, id: &'a str) -> PortFuture<'a, ()>;
    /// A token was refreshed. Not a change of the provider or account: it has no effects,
    /// since blocked turns must not be retried on every refresh.
    fn credential_refreshed<'a>(&'a self, owner: CredentialOwner<'a>) -> PortFuture<'a, ()>;
}
