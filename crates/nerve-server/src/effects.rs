//! Every effect one service has on another, in the order of
//! `docs/proposals/rust-migration/couplings.md`. Clients learn of changes from
//! the notice sink; services are told here, before that notice.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use nerve_core::Engine;
use nerve_core::ports::{CoreEffects, ProjectCleanup};
use nerve_pi::effects::{AccountEffects, CredentialOwner};
use nerve_pi::ports::PortFuture;
use tokio::sync::mpsc;

use crate::ws::hub::Hub;

/// The effects that run after their cause returned, in the order of the causes.
#[derive(Debug, PartialEq, Eq)]
enum Later {
    RetryBlockedWork,
}

#[derive(Default)]
pub struct Effects {
    /// Bumped by every change of providers or accounts. Area 04's admission and
    /// agent resources are current only while it has not moved.
    credential_epoch: AtomicU64,
    later: OnceLock<mpsc::UnboundedSender<Later>>,
    hub: OnceLock<Arc<Hub>>,
}

impl Effects {
    pub fn credential_epoch(&self) -> u64 {
        self.credential_epoch.load(Ordering::Acquire)
    }

    /// Starts the queue of later effects. It ends with the last `Effects`.
    pub fn bind(&self, engine: Engine, hub: Arc<Hub>) {
        let _ = self.hub.set(hub);
        let (sender, mut queued) = mpsc::unbounded_channel();
        if self.later.set(sender).is_err() {
            return;
        }
        tokio::spawn(async move {
            while let Some(effect) = queued.recv().await {
                match effect {
                    Later::RetryBlockedWork => {
                        if let Err(error) = engine.retry_configuration_blocked(None).await {
                            tracing::warn!(%error, "blocked work was not retried");
                        }
                    }
                }
            }
        });
    }

    fn later(&self, effect: Later) {
        if let Some(queue) = self.later.get() {
            let _ = queue.send(effect);
        }
    }

    /// Settings, provider catalog, provider sign-in or accounts changed.
    fn credentials_changed(&self) -> PortFuture<'_, ()> {
        Box::pin(async {
            self.credential_epoch.fetch_add(1, Ordering::AcqRel);
            self.later(Later::RetryBlockedWork);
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
    async fn conversations_deleted(&self, ids: &[String]) {
        if let Some(hub) = self.hub.get() {
            ids.iter().for_each(|id| hub.conversation_deleted(id));
        }
    }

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

#[cfg(test)]
#[path = "tests/effects.rs"]
mod tests;
