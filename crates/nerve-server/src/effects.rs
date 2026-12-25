//! Every effect one service has on another, in the order of
//! `docs/proposals/rust-migration/couplings.md`. Clients learn of changes from
//! the notice sink; services are told here, before that notice.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use nerve_config::fence::Counter;
use nerve_core::Engine;
use nerve_core::ports::{CoreEffects, ProjectCleanup};
use nerve_pi::accounts::refresh;
use nerve_pi::effects::{AccountEffects, CredentialOwner};
use nerve_pi::operations::Operations;
use nerve_pi::ports::PortFuture;
use tokio::runtime::Handle;
use tokio::sync::mpsc;

use crate::ws::hub::Hub;
use nerve_workspace::activity::UnreadableConversations;
use nerve_workspace::jobs::JobBell;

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
    /// Request captures are current only while it has not moved.
    pub resources: Counter,
    /// With the runtime to report on: a failed read is noticed on the database
    /// thread.
    unreadable: OnceLock<(Arc<UnreadableConversations>, Handle)>,
    /// The sign-in notices of the credential refresh job.
    job_notices: OnceLock<(Arc<Operations>, JobBell)>,
}

impl Effects {
    /// The activity that lists conversations which cannot be loaded.
    pub fn report_unreadable(&self, activity: Arc<UnreadableConversations>) {
        let _ = self.unreadable.set((activity, Handle::current()));
    }

    /// Lets an account that is ready again, or gone, take its notice with it.
    pub fn clear_job_notices(&self, accounts: Arc<Operations>, bell: JobBell) {
        let _ = self.job_notices.set((accounts, bell));
    }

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
            self.resources.bump();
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

    fn account_changed<'a>(&'a self, kind: &'a str, id: &'a str) -> PortFuture<'a, ()> {
        // Apart, because the accounts service reports while it holds the account.
        if let Some((operations, bell)) = self.job_notices.get().cloned() {
            let (kind, id) = (kind.to_owned(), id.to_owned());
            tokio::spawn(async move {
                let accounts = &operations.accounts;
                if let Err(error) = refresh::reconcile_notice(accounts, &bell, &kind, &id).await {
                    tracing::warn!(%error, "an account notice was not reconciled");
                }
            });
        }
        self.credentials_changed()
    }

    fn credential_refreshed<'a>(&'a self, _owner: CredentialOwner<'a>) -> PortFuture<'a, ()> {
        Box::pin(async {})
    }
}

#[async_trait]
impl CoreEffects for Effects {
    async fn conversations_deleted(&self, ids: &[String]) {
        for id in ids {
            if let Some(hub) = self.hub.get() {
                hub.conversation_deleted(id);
            }
            if let Some((unreadable, _)) = self.unreadable.get() {
                unreadable.forget(id).await;
            }
        }
    }

    fn conversation_unreadable(&self, conversation_id: &str, operation: &str, message: &str) {
        tracing::warn!(
            conversation_id,
            operation,
            "cannot read the conversation: {message}"
        );
        if let Some((unreadable, runtime)) = self.unreadable.get().cloned() {
            let (id, message) = (conversation_id.to_owned(), message.to_owned());
            runtime.spawn(async move { unreadable.report(&id, &message).await });
        }
    }
}

#[async_trait]
impl ProjectCleanup for Effects {
    async fn project_deleted(&self, _project_id: &str) {}
}

#[cfg(test)]
#[path = "tests/effects.rs"]
mod tests;
