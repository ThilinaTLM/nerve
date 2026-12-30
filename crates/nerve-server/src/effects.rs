//! Every effect one service has on another. Clients learn of changes from
//! the notice sink; services are told here, before that notice.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use nerve_config::agent::service::AgentService;
use nerve_config::fence::Counter;
use nerve_config::home::HomeSettings;
use nerve_config::permissions::PermissionSource;
use nerve_core::Engine;
use nerve_core::ports::{CoreEffects, ProjectCleanup};
use nerve_pi::accounts::refresh;
use nerve_pi::effects::{AccountEffects, CredentialOwner};
use nerve_pi::operations::Operations;
use nerve_pi::ports::PortFuture;
use tokio::runtime::Handle;
use tokio::sync::mpsc;

use crate::adapters::extensions::Extensions;
use crate::adapters::titles::Titles;
use crate::iroh::IrohService;
use crate::tunnel::TunnelService;
use crate::ws::hub::Hub;
use nerve_workspace::activity::UnreadableConversations;
use nerve_workspace::completions::{Cause, CompletionService};
use nerve_workspace::jobs::JobBell;

/// Applies the saved speech and dictation settings: `(speech, transcription)` changed.
pub type VoiceReconcile = Box<dyn Fn(bool, bool) -> PortFuture<'static, ()> + Send + Sync>;

/// The effects that run after their cause returned, in the order of the causes.
#[derive(Debug, PartialEq, Eq)]
enum Later {
    /// Of one conversation, or of all.
    ReconcilePlanReviews(Option<String>),
    RetryBlockedWork(Option<String>),
    PublishAgentSummary(String),
}

type ProjectDeleted = dyn Fn(&str) + Send + Sync;
type Followup = dyn Fn() + Send + Sync;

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
    /// What admission and agent resources are built from.
    configuration: OnceLock<(AgentService, PermissionSource)>,
    tunnel: OnceLock<TunnelService>,
    iroh: OnceLock<IrohService>,
    titles: OnceLock<Titles>,
    /// The sign-in notices of the credential refresh job.
    job_notices: OnceLock<(Arc<Operations>, JobBell)>,
    extensions: OnceLock<Extensions>,
    /// What the file and git services drop when a project is deleted.
    on_project_deleted: OnceLock<Box<ProjectDeleted>>,
    /// The completion sources, and what else follows a change of sign-ins.
    completions: OnceLock<(CompletionService, Box<Followup>)>,
    /// Speech and dictation take saved settings before the save replies.
    voice_settings: OnceLock<VoiceReconcile>,
}

impl Effects {
    /// Deleted projects take their extension data along; shutdown closes their MCP
    /// connections.
    pub fn bind_extensions(self: &Arc<Self>, extensions: Extensions) {
        extensions.bound_to(self);
        let _ = self.extensions.set(extensions);
    }

    pub async fn close_extensions(&self) {
        if let Some(extensions) = self.extensions.get() {
            extensions.shutdown().await;
        }
    }

    /// Sets what the file and git services drop when a project is deleted.
    pub fn on_project_deleted(&self, drop: impl Fn(&str) + Send + Sync + 'static) {
        let _ = self.on_project_deleted.set(Box::new(drop));
    }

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
                    Later::ReconcilePlanReviews(conversation) => {
                        let id = conversation.as_deref();
                        if let Err(error) = engine.reconcile_plan_reviews(id).await {
                            tracing::warn!(%error, "plan reviews were not reconciled");
                        }
                    }
                    Later::RetryBlockedWork(conversation) => {
                        let id = conversation.as_deref();
                        if let Err(error) = engine.retry_configuration_blocked(id).await {
                            tracing::warn!(%error, "blocked work was not retried");
                        }
                    }
                    Later::PublishAgentSummary(id) => {
                        if let Err(error) = engine.publish_agent_summary(&id).await {
                            tracing::warn!(%error, "an agent summary was not published");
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

    /// The agent settings a conversation's row shows changed.
    pub fn agent_summary_changed(&self, conversation_id: &str) {
        self.later(Later::PublishAgentSummary(conversation_id.to_owned()));
    }

    /// Takes the services whose caches the causes below invalidate.
    pub fn bind_configuration(&self, agents: AgentService, permissions: PermissionSource) {
        let _ = self.configuration.set((agents, permissions));
    }

    pub fn configuration(&self) -> Option<&(AgentService, PermissionSource)> {
        self.configuration.get()
    }

    pub fn bind_titles(&self, titles: Titles) {
        let _ = self.titles.set(titles);
    }

    pub fn bind_tunnel(&self, tunnel: TunnelService) {
        let _ = self.tunnel.set(tunnel);
    }

    pub fn bind_iroh(&self, iroh: IrohService) {
        let _ = self.iroh.set(iroh);
    }

    pub fn bind_completions(
        &self,
        completions: CompletionService,
        on_sign_in: Box<dyn Fn() + Send + Sync>,
    ) {
        let _ = self.completions.set((completions, on_sign_in));
    }

    pub fn bind_voice_settings(&self, reconcile: VoiceReconcile) {
        let _ = self.voice_settings.set(reconcile);
    }

    pub async fn reconcile_voice(&self, speech: bool, transcription: bool) {
        if let Some(reconcile) = self.voice_settings.get() {
            reconcile(speech, transcription).await;
        }
    }

    fn invalidate_completions(&self, cause: Cause) {
        if let Some((completions, _)) = self.completions.get() {
            completions.invalidate(cause);
        }
    }

    /// Prepared admissions and request captures are no longer current.
    fn invalidate_configuration(&self) {
        if let Some((agents, permissions)) = self.configuration.get() {
            permissions.invalidate();
            agents.invalidate_resources();
        }
    }

    /// Permission rules changed, a configuration review was decided or a project
    /// configuration problem was resolved.
    pub fn configuration_published(&self) {
        self.invalidate_configuration();
        self.later(Later::RetryBlockedWork(None));
    }

    /// A project was created, moved or deleted: what was built from the old list is
    /// no longer current.
    pub fn projects_changed(&self) {
        self.resources.bump();
        self.invalidate_configuration();
    }

    /// A profile or the defaults of new conversations changed.
    pub fn admission_invalidated(&self) {
        if let Some((_, permissions)) = self.configuration.get() {
            permissions.invalidate();
        }
    }

    /// An agent configuration or profile document changed, was written or was
    /// reloaded; `conversation` when it belongs to one.
    pub fn agent_configuration_changed(&self, conversation: Option<&str>) {
        if let Some((_, permissions)) = self.configuration.get() {
            permissions.invalidate();
        }
        let id = conversation.map(str::to_owned);
        self.invalidate_completions(Cause::AgentConfigurationChanged {
            project_id: None,
            conversation_id: id.clone(),
        });
        self.later(Later::ReconcilePlanReviews(id.clone()));
        self.later(Later::RetryBlockedWork(id));
    }

    /// The user saved settings.
    pub fn settings_changed(&self) {
        if let Some(titles) = self.titles.get() {
            titles.settings_changed();
        }
        self.invalidate_completions(Cause::SettingsChanged { project_id: None });
        self.publish_dependencies();
    }

    /// The tunnel applies after the save has replied.
    pub fn apply_tunnel(&self, settings: &HomeSettings) {
        let Some(tunnel) = self.tunnel.get().cloned() else {
            return;
        };
        match crate::tunnel::host::wanted(settings) {
            Ok(wanted) => {
                tokio::spawn(async move { tunnel.apply(wanted).await });
            }
            Err(error) => tracing::warn!(%error, "cannot read the tunnel settings"),
        }
    }

    /// Like the tunnel, after the save has replied.
    pub fn apply_iroh(&self) {
        if let Some(iroh) = self.iroh.get().cloned() {
            tokio::spawn(async move { iroh.apply().await });
        }
    }

    fn publish_credentials(&self) {
        self.publish_dependencies();
        // Automatic dictation follows the sign-in; a settings save reconciles what it names.
        if let Some((_, on_sign_in)) = self.completions.get() {
            on_sign_in();
        }
    }

    /// What prepared captures and completions depend on changed.
    fn publish_dependencies(&self) {
        self.credential_epoch.fetch_add(1, Ordering::AcqRel);
        self.resources.bump();
        self.invalidate_configuration();
        self.invalidate_completions(Cause::ProvidersChanged);
        self.later(Later::RetryBlockedWork(None));
    }

    /// Settings, provider catalog, provider sign-in or accounts changed.
    fn credentials_changed(&self) -> PortFuture<'_, ()> {
        Box::pin(async { self.publish_credentials() })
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
        // Not `credentials_changed`: dictation follows provider sign-ins only.
        Box::pin(async { self.publish_dependencies() })
    }

    fn credential_refreshed<'a>(&'a self, _owner: CredentialOwner<'a>) -> PortFuture<'a, ()> {
        Box::pin(async {})
    }
}

#[async_trait]
impl CoreEffects for Effects {
    async fn conversations_deleted(&self, ids: &[String]) {
        if !ids.is_empty() {
            self.invalidate_completions(Cause::SubagentsChanged(None));
        }
        for id in ids {
            if let Some((agents, _)) = self.configuration.get() {
                agents.forget_conversation(id);
            }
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
    async fn project_deleted(&self, project_id: &str) {
        // Completions first: they read through what is dropped next.
        if let Some((completions, _)) = self.completions.get() {
            completions.dispose_project(project_id).await;
        }
        self.projects_changed();
        if let Some(drop) = self.on_project_deleted.get() {
            drop(project_id);
        }
        if let Some(extensions) = self.extensions.get() {
            extensions.project_deleted(project_id).await;
        }
    }
}

#[cfg(test)]
#[path = "tests/effects.rs"]
mod tests;
