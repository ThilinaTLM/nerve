//! Every effect one service has on another, in the order of
//! `docs/proposals/rust-migration/couplings.md`. Clients learn of changes from
//! the notice sink; services are told here, before that notice.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use nerve_core::ports::{CoreEffects, ProjectCleanup};
use nerve_pi::effects::{AccountEffects, CredentialOwner};
use nerve_pi::ports::PortFuture;

/// Bumped by every change of providers or accounts. Area 04's admission and
/// agent resources are current only while it has not moved.
#[derive(Default)]
pub struct Effects {
    credential_epoch: Arc<AtomicU64>,
}

impl Effects {
    pub fn credential_epoch(&self) -> u64 {
        self.credential_epoch.load(Ordering::Acquire)
    }

    fn credentials_changed(&self) -> PortFuture<'_, ()> {
        Box::pin(async {
            self.credential_epoch.fetch_add(1, Ordering::AcqRel);
        })
    }
}

impl AccountEffects for Effects {
    fn provider_credentials_changed<'a>(&'a self, _provider: &'a str) -> PortFuture<'a, ()> {
        self.credentials_changed()
    }

    fn provider_signed_in<'a>(&'a self, _provider: &'a str) -> PortFuture<'a, ()> {
        self.credentials_changed()
    }

    fn provider_catalog_changed<'a>(&'a self, _provider: &'a str) -> PortFuture<'a, ()> {
        self.credentials_changed()
    }

    fn account_changed<'a>(&'a self, _kind: &'a str, _id: &'a str) -> PortFuture<'a, ()> {
        self.credentials_changed()
    }

    fn credential_refreshed<'a>(&'a self, _owner: CredentialOwner<'a>) -> PortFuture<'a, ()> {
        Box::pin(async {})
    }
}

#[async_trait]
impl CoreEffects for Effects {
    async fn conversations_deleted(&self, _ids: &[String]) {}

    fn conversation_unreadable(&self, conversation_id: &str, operation: &str, message: &str) {
        tracing::warn!(
            conversation_id,
            operation,
            "cannot read the conversation: {message}"
        );
    }
}

#[async_trait]
impl ProjectCleanup for Effects {
    async fn project_deleted(&self, _project_id: &str) {}
}
