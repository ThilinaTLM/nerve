//! Builds the services once storage is ready: `new`, then `bind` their
//! neighbours, then `start`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Context;
use nerve_config::home::HomeSettings;
use nerve_core::IdSource;
use nerve_core::{Engine, Options, Ports, RandomIds, SystemClock};
use nerve_pi::credentials::{BridgeHost, CredentialStore};
use nerve_pi::sidecar::{Sidecar, SidecarConfig, Timeouts, spawn_environment};
use nerve_storage::db::Db;
use nerve_storage::paths::HomePaths;
use nerve_storage::secrets::SecretStore;
use nerve_tools::EngineCatalog;
use nerve_tools::catalog::Catalog;
use nerve_tools::compat_js::{CompatBundle, PolicyHost};
use nerve_workspace::activity::{Activities, UnreadableConversations};
use nerve_workspace::notes::ScratchNotes;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::access::service::AccessService;
use crate::adapters::accounts::{self, AccountsContext, ProviderSettings};
use crate::adapters::agent::agent_configuration;
use crate::adapters::models::{Catalogue, PiModels, Secrets};
use crate::adapters::resources::AgentResources;
use crate::adapters::stubs::Stubs;
use crate::adapters::tool_ports::tool_ports;
use crate::assets::Assets;
use crate::effects::Effects;
use crate::http::auth::ApiGate;
use crate::lifecycle::VERSION;
use crate::rpc;
use crate::rpc::registry::Registry;
use crate::rpc::workspace::{Conversations, WorkspaceNotices};
use crate::ws::hub::{Changes, Hub};
use crate::ws::upgrade::Channels;

/// What the composition root knows before storage is ready.
#[derive(Clone)]
pub struct Environment {
    pub home: PathBuf,
    pub assets: Assets,
    pub node: PathBuf,
    pub daemon_id: String,
    /// `NERVE_OAUTH_REFRESH`, also for the accounts service.
    pub oauth_refresh: bool,
}

/// Set with the last handler; a gap then stops the start.
const EVERY_OPERATION_HANDLED: bool = false;

pub struct Services {
    maintenance: nerve_workspace::maintenance::Maintenance,
    pub engine: Engine,
    pub hub: Arc<Hub>,
    pub sidecar: Arc<Sidecar>,
    pub accounts: Arc<nerve_pi::operations::Operations>,
    pub settings: HomeSettings,
    jobs: nerve_workspace::jobs::BackgroundJobs,
}

impl Services {
    pub async fn start(
        environment: &Environment,
        db: Db,
        gate: ApiGate,
        running: TaskTracker,
        cancel: CancellationToken,
        access: Option<Arc<AccessService>>,
    ) -> anyhow::Result<(Services, Channels)> {
        let home = &environment.home;
        let effects = Arc::new(Effects::default());
        let hub = Arc::new(Hub::default());

        let libraries = policy_host(&environment.assets)?;
        let catalog = Arc::new(Catalog::new().context("the tool catalog is invalid")?);

        let credentials = Arc::new(CredentialStore::new(SecretStore::new(home)));
        let host = BridgeHost::new(
            credentials.clone(),
            home.join("cache/pi-ai-models.json"),
            effects.clone(),
        );
        let sidecar = Arc::new(Sidecar::start(
            SidecarConfig {
                node: environment.node.clone(),
                script: environment.assets.pi_sidecar().join("main.js"),
                env: spawn_environment(|name| std::env::var(name).ok()),
                version: VERSION.to_owned(),
                dev_bench: false,
                test_providers: false,
                oauth_refresh: environment.oauth_refresh,
                timeouts: Timeouts::default(),
            },
            Arc::new(host),
        ));
        let secrets = Arc::new(Secrets(SecretStore::new(home)));
        let model_catalog: Arc<nerve_pi::catalog::Catalog> = Arc::default();
        let models = nerve_pi::models::Models::new(
            sidecar.clone(),
            model_catalog.clone(),
            secrets.clone(),
            secrets.clone(),
        );
        let catalogue = Catalogue::new(models, model_catalog.clone());
        let home_settings = HomeSettings::new(HomePaths::new(home));
        home_settings
            .load(false)
            .await
            .context("cannot read the home configuration")?;
        let providers = Arc::new(ProviderSettings::new(home_settings.clone()));

        let account_db = db.clone();
        let engine = Engine::new(Options {
            db,
            clock: Arc::new(SystemClock),
            ids: Arc::new(RandomIds),
            data_dir: home.join("data"),
            inline_files: false,
        });
        let stubs = Arc::new(Stubs);
        let tools = tool_ports(
            &environment.assets,
            home,
            account_db.clone(),
            catalog.clone(),
            libraries.clone(),
            Arc::new(AgentResources(catalogue.clone())),
        )
        .await?;
        // Settings are resolved against the model list, also where nothing prepares it first.
        if let Err(error) = catalogue.ready().await {
            tracing::warn!(%error, "the model catalog cannot be loaded");
        }
        let configuration = Arc::new(
            agent_configuration(
                home,
                &environment.assets.skills(),
                &tools,
                catalog.clone(),
                effects.resources.clone(),
            )
            .await?,
        );
        engine.bind(Ports {
            configuration: configuration.clone(),
            permissions: tools.permissions,
            delegation: configuration,
            models: Arc::new(PiModels::new(catalogue.clone(), providers.clone())),
            catalog: Arc::new(EngineCatalog::new(catalog, libraries.clone())),
            host: tools.host,
            processes: tools.processes,
            git_remotes: stubs.clone(),
            project_cleanup: effects.clone(),
            effects: effects.clone(),
            titles: stubs,
            changes: Arc::new(Changes(hub.clone())),
        });
        effects.bind(engine.clone(), hub.clone());
        // Before recovery, so that what recovery finishes still notifies.
        let mut known = Vec::new();
        for project in engine
            .list_projects()
            .await
            .context("cannot list projects")?
        {
            hub.project_named(&project.id, &project.name);
            let summaries = engine.list_conversations(&project.id, None).await;
            known.extend(summaries.context("cannot list conversations")?);
        }
        if let Some(access) = access {
            hub.attach_push(access, known);
        }
        engine.start().await.context("recovery failed")?;

        let mut registry = Registry::new(running);
        rpc::conversations::register(&mut registry, &engine, &hub)?;
        let workspace_notices = Arc::new(WorkspaceNotices(hub.clone()));
        let activities = Activities::new(workspace_notices.clone());
        let unreadable = Arc::new(UnreadableConversations::new(
            activities.clone(),
            Arc::new(Conversations {
                db: account_db.clone(),
                engine: engine.clone(),
            }),
        ));
        effects.report_unreadable(unreadable.clone());
        let notes = ScratchNotes::new(
            Arc::new(account_db.clone()),
            workspace_notices.clone(),
            Arc::new(|| RandomIds.create("note")),
        );
        let storage_db = account_db.clone();
        rpc::workspace::register(&mut registry, &activities, &unreadable, &notes)?;
        rpc::platform::register(&mut registry, &hub, Arc::default())?;
        let accounts = Arc::new(
            accounts::operations(AccountsContext {
                home,
                db: account_db,
                engine: engine.clone(),
                hub: hub.clone(),
                sidecar: sidecar.clone(),
                catalog: model_catalog,
                credentials,
                providers,
                header_secrets: secrets,
                effects: effects.clone(),
                oauth_refresh: environment.oauth_refresh,
            })
            .await?,
        );
        rpc::accounts::register(&mut registry, &accounts, &catalogue)?;
        let jobs = rpc::jobs::start(
            &mut registry,
            workspace_notices,
            &activities,
            &accounts,
            &effects,
        )?;
        let maintenance = rpc::storage::register(
            &mut registry,
            home,
            storage_db,
            &engine,
            Arc::new(WorkspaceNotices(hub.clone())),
            &activities,
        )?;
        let missing = registry.missing();
        if !missing.is_empty() {
            anyhow::ensure!(
                !EVERY_OPERATION_HANDLED,
                "operations without a handler: {missing:?}"
            );
            tracing::warn!(
                count = missing.len(),
                ?missing,
                "operations without a handler"
            );
        }
        let channels = Channels {
            gate,
            hub: hub.clone(),
            engine: engine.clone(),
            operations: registry.seal()?,
            daemon_id: environment.daemon_id.clone(),
            cancel,
        };
        let services = Services {
            engine,
            hub,
            sidecar,
            accounts,
            jobs,
            maintenance,
            settings: home_settings,
        };
        Ok((services, channels))
    }

    /// Clients hear first; then what produces changes stops, before storage.
    pub async fn shutdown(&self) {
        self.hub.shutdown().await;
        self.jobs.stop().await;
        self.maintenance.shutdown().await;
        if let Err(error) = self.engine.close().await {
            tracing::warn!(%error, "the engine did not close cleanly");
        }
        self.sidecar.shutdown().await;
    }
}

fn policy_host(assets: &Assets) -> anyhow::Result<PolicyHost> {
    let directory: &Path = &assets.sandbox();
    let bundle = CompatBundle::load(directory)
        .with_context(|| format!("cannot read the sandbox in {}", directory.display()))?;
    PolicyHost::start(bundle).context("cannot start the policy thread")
}
