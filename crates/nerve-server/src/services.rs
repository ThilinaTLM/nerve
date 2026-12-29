//! Builds the services once storage is ready: `new`, then `bind` their
//! neighbours, then `start`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::shutdown::Steps;
use anyhow::Context;
use nerve_config::home::HomeSettings;
use nerve_config::permissions::PermissionSource;
use nerve_core::IdSource;
use nerve_core::{Engine, Options, Ports, RandomIds, SystemClock};
use nerve_pi::credentials::{BridgeHost, CredentialKey, CredentialStore};
use nerve_pi::sidecar::{Sidecar, SidecarConfig, Timeouts, dev_bench_enabled, spawn_environment};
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
use crate::adapters::check_ins::CheckIns;
use crate::adapters::configuration::AgentConfiguration;
use crate::adapters::extensions::{CodexSignIn, ModelSources};
use crate::adapters::models::{Catalogue, PiModels, Secrets};
use crate::adapters::resources::AgentResources;
use crate::adapters::titles::Titles;
use crate::adapters::tool_ports::tool_ports;
use crate::assets::Assets;
use crate::daemon::Storage;
use crate::diagnostics::layer::LogSink;
use crate::diagnostics::startup::Parts;
use crate::effects::Effects;
use crate::files_git::{self, FilesGit};
use crate::http::auth::ApiGate;
use crate::http::routes::settings_health::SettingsHealthRoutes;
use crate::lifecycle::VERSION;
use crate::rpc;
use crate::rpc::registry::Registry;
use crate::rpc::workspace::{Conversations, WorkspaceNotices};
use crate::workbench::{self, Workbench};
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
    /// The application log, when it is on.
    pub logs: Option<LogSink>,
    pub started_at: String,
    /// The bound `host:port`.
    pub address: String,
    /// How processes are contained, as the status reports it.
    pub containment: serde_json::Value,
    /// Performance diagnostics are on.
    pub performance: bool,
    pub limits: nerve_core::Limits,
    /// Agent commands that run at once.
    pub commands: usize,
}

/// Set with the last handler; a gap then stops the start.
const EVERY_OPERATION_HANDLED: bool = true;

pub struct Services {
    pub effects: Arc<Effects>,
    maintenance: nerve_workspace::maintenance::Maintenance,
    pub engine: Engine,
    pub hub: Arc<Hub>,
    pub sidecar: Arc<Sidecar>,
    pub accounts: Arc<nerve_pi::operations::Operations>,
    pub settings: HomeSettings,
    configuration: Arc<AgentConfiguration>,
    permissions: PermissionSource,
    jobs: nerve_workspace::jobs::BackgroundJobs,
    files_git: Arc<FilesGit>,
    surface: files_git::Surface,
    workbench: Workbench,
}

impl Services {
    pub async fn start(
        environment: &Environment,
        storage: Storage,
        gate: ApiGate,
        running: TaskTracker,
        cancel: CancellationToken,
        access: Option<Arc<AccessService>>,
        parts: &mut Parts,
    ) -> anyhow::Result<(Services, Channels)> {
        let Storage {
            db,
            unfinished: fresh_home,
            ..
        } = storage;
        let home = &environment.home;
        let effects = Arc::new(Effects::default());
        let hub = Arc::new(Hub::default());

        let key = tokio::task::spawn_blocking(CredentialKey::generate);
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
                dev_bench: dev_bench_enabled(|name| std::env::var(name).ok()),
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
            .load(fresh_home)
            .await
            .context("cannot read the home configuration")?;
        let providers = Arc::new(ProviderSettings::new(home_settings.clone()));

        let account_db = db.clone();
        let git = files_git::git_service(account_db.clone())?;
        let engine = Engine::new(Options {
            db,
            clock: Arc::new(SystemClock),
            ids: Arc::new(RandomIds),
            data_dir: home.join("data"),
            inline_files: false,
            limits: environment.limits,
        });
        parts.end("settings");
        let tools = tool_ports(
            &environment.assets,
            home,
            account_db.clone(),
            catalog.clone(),
            libraries.clone(),
            Arc::new(AgentResources(catalogue.clone(), providers.clone())),
            {
                let effects = effects.clone();
                Arc::new(move || effects.credential_epoch())
            },
            nerve_tools::host::CommandSlots::new(environment.commands),
        )
        .await?;
        parts.end("tools");
        // Extension settings, account kinds and direct tools are known from the start.
        tools.extensions.warm().await;
        tools.extensions.bind_models(ModelSources::new(
            catalogue.clone(),
            providers.clone(),
            tools.agents.clone(),
        ));
        parts.end("extensions");
        // Settings are resolved against the model list, also where nothing prepares it first.
        if let Err(error) = catalogue.ready().await {
            tracing::warn!(%error, "the model catalog cannot be loaded");
        }
        parts.end("models");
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
        parts.end("configuration");
        let tool_names = catalog
            .descriptors()
            .into_iter()
            .map(|tool| {
                let name = serde_json::to_value(&tool.name).unwrap_or_default();
                let name = name.as_str().unwrap_or_default().to_owned();
                (name, tool.description)
            })
            .collect();
        let model_port = Arc::new(PiModels::new(catalogue.clone(), providers.clone()));
        let titles = Titles::new(home_settings.clone(), model_port.clone());
        effects.bind_titles(titles.clone());
        let permissions = tools.source.clone();
        let tool_catalog = catalog.clone();
        engine.bind(Ports {
            configuration: configuration.clone(),
            permissions: tools.permissions,
            delegation: configuration.clone(),
            models: model_port,
            catalog: Arc::new(EngineCatalog::new(catalog.clone(), libraries.clone())),
            host: tools.host,
            processes: tools.processes,
            git_remotes: Arc::new(files_git::Remotes(git.clone())),
            project_cleanup: effects.clone(),
            effects: effects.clone(),
            titles: Arc::new(titles.clone()),
            check_ins: Arc::new(CheckIns(home_settings.clone())),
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
        parts.end("projects");
        engine.start().await.context("recovery failed")?;
        engine.watch_background_work();
        parts.end("recovery");

        let mut registry = Registry::new(running);
        rpc::conversations::register(&mut registry, &engine, &hub, &effects)?;
        rpc::conversations::register_previews(&mut registry, &engine, &titles)?;
        let suggestion_resources = workbench::SuggestionResources::new(home);
        let template_resources = workbench::TemplateResources::default();
        let launch_resources = workbench::LaunchResources::default();
        rpc::configuration::start(
            &mut registry,
            rpc::configuration::Dependencies {
                home: home.to_owned(),
                configuration: configuration.clone(),
                permissions: tools.source.clone(),
                settings: home_settings.clone(),
                engine: engine.clone(),
                hub: hub.clone(),
                effects: effects.clone(),
                extensions: &tools.extensions,
                tools: tool_catalog,
                models: catalogue.clone(),
                providers: providers.clone(),
                launch_resources: Box::new(launch_resources.clone()),
                more_resources: vec![
                    Box::new(suggestion_resources.clone()),
                    Box::new(template_resources.clone()),
                ],
                more_reviews: vec![
                    Arc::new(suggestion_resources.clone()),
                    Arc::new(template_resources.clone()),
                ],
            },
        )?;
        // What completions depend on hears of a change before clients do.
        let causes = workbench::Causes::default();
        let workspace_notices = causes.notices(hub.clone());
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
        rpc::platform::register_logs(&mut registry, home, environment.logs.clone())?;
        rpc::platform::register_tools(&mut registry, catalog.clone())?;
        let accounts = Arc::new(
            accounts::operations(AccountsContext {
                home,
                db: account_db,
                facts: tools.facts.clone(),
                extensions: &tools.extensions,
                hub: hub.clone(),
                sidecar: sidecar.clone(),
                catalog: model_catalog,
                credentials: credentials.clone(),
                providers,
                header_secrets: secrets,
                effects: effects.clone(),
                oauth_refresh: environment.oauth_refresh,
                key,
            })
            .await?,
        );
        rpc::accounts::register(&mut registry, &accounts, &catalogue)?;
        tools.extensions.bind_images(CodexSignIn {
            store: credentials.clone(),
            credentials: accounts.credentials.clone(),
        });
        parts.end("accounts");
        let files_git = Arc::new(FilesGit::start(
            &mut registry,
            git.clone(),
            workspace_notices.clone(),
            &activities,
            causes.path_indexes(),
        )?);
        files_git.couple(&hub, &effects);
        let jobs = rpc::jobs::start(
            &mut registry,
            workspace_notices.clone(),
            &activities,
            &accounts,
            &effects,
        )?;
        let maintenance = rpc::storage::register(
            &mut registry,
            home,
            storage_db.clone(),
            &engine,
            Arc::new(WorkspaceNotices(hub.clone())),
            &activities,
        )?;
        let projects: Arc<dyn nerve_workspace::ports::Projects> =
            Arc::new(workbench::CachedProjects::new(
                Arc::new(files_git::StoredProjects(storage_db.clone())),
                effects.resources.clone(),
            ));
        let path_indexes = causes.path_indexes();
        let workbench = Workbench::start(
            &mut registry,
            workbench::Dependencies {
                home: home.to_owned(),
                projects: projects.clone(),
                db: storage_db,
                engine: engine.clone(),
                hub: hub.clone(),
                effects: effects.clone(),
                causes,
                notices: workspace_notices,
                activities: activities.clone(),
                settings: home_settings.clone(),
                git,
                pr_sync: files_git.pr_sync(),
                issue_sync: files_git.issue_sync(),
                agents: tools.agents.clone(),
                facts: tools.facts.clone(),
                trust: tools.files.trust.clone(),
                projects_migration: tools.files.migrations.clone(),
                skills: configuration.skills.clone(),
                tools: tool_names,
                extensions: &tools.extensions,
                credential_store: credentials,
                credentials: accounts.credentials.clone(),
                maintenance: maintenance.clone(),
                suggestion_resources,
                template_resources,
                launch_resources,
            },
        )?;
        let surface = files_git::Surface::start(&mut registry, home, projects, path_indexes)?;
        rpc::extensions::register(&mut registry, &tools.extensions)?;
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
        parts.end("workbench");
        workbench.load().await;
        parts.end("launchLogs");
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
            files_git,
            surface,
            workbench,
            effects,
            maintenance,
            settings: home_settings,
            configuration,
            permissions,
        };
        Ok((services, channels))
    }

    /// `/api/settings/health`.
    pub fn settings_health(&self, home: &Path) -> Arc<SettingsHealthRoutes> {
        Arc::new(SettingsHealthRoutes {
            home: home.to_owned(),
            settings: self.settings.clone(),
            permissions: self.permissions.clone(),
            effects: self.effects.clone(),
            hub: self.hub.clone(),
        })
    }

    /// What the status route says about editors and terminals.
    pub fn desktop_tools(&self) -> Arc<dyn crate::http::routes::status::DesktopTools> {
        self.surface.desktop_tools()
    }

    /// The HTTP routes of the workbench services.
    pub fn workbench_routes(&self) -> axum::Router {
        self.workbench.routes().merge(self.surface.routes())
    }

    pub fn launches(&self) -> nerve_workspace::launches::Launches {
        self.workbench.launches()
    }

    /// Clients hear first; then what produces changes stops, before storage.
    pub async fn shutdown(&self, steps: &Steps) {
        steps.run("hub", self.hub.shutdown()).await;
        // Jobs and maintenance stop before anything they use.
        steps.run("jobs", self.jobs.stop()).await;
        steps.run("workbench", self.workbench.shutdown()).await;
        steps.run("maintenance", self.maintenance.shutdown()).await;
        steps.run("files and git", self.files_git.shutdown()).await;
        if let Err(error) = steps.run("engine", self.engine.close()).await {
            tracing::warn!(%error, "the engine did not close cleanly");
        }
        // After the engine: a running MCP call would otherwise fail and be settled,
        // instead of being left for recovery.
        let extensions = self.effects.close_extensions();
        steps.run("extensions", extensions).await;
        // Last of the producers: the ones above settle their activities first.
        self.workbench.dispose_activities();
        self.configuration.skills.agent_browser.close();
        self.configuration.skills.browser_valet.close();
        steps.run("usage", self.accounts.usage.stop()).await;
        steps.run("sidecar", self.sidecar.shutdown()).await;
    }
}

fn policy_host(assets: &Assets) -> anyhow::Result<PolicyHost> {
    let directory: &Path = &assets.sandbox();
    let bundle = CompatBundle::load(directory)
        .with_context(|| format!("cannot read the sandbox in {}", directory.display()))?;
    PolicyHost::start(bundle).context("cannot start the policy thread")
}
