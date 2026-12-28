//! Area 08 in the server: the extension catalog, `quick_script` and the direct tools of
//! extensions, and what their code reaches.

mod accounts;
mod broker;
mod couple;
mod mcp;
mod models;
mod panels;
mod resources;
mod reviews;
mod runtimes;
mod target;
mod trust;
mod views;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use anyhow::Context;
use async_trait::async_trait;
use nerve_config::agent::documents::Files;
use nerve_config::agent::service::{AgentService, Effective};
use nerve_config::capture::Captures;
use nerve_config::extensions::{Context as SettingsContext, ExtensionSettings, UpTo};
use nerve_config::ports::ProjectLookup;
use nerve_config::trust::TrustStore;
use nerve_contracts::ExtensionsGetResultImageModelsItem;
use nerve_core::ports::{HostCall, Permissions};
use nerve_extensions::catalog::{Catalog, InstalledSources};
use nerve_extensions::engine::{CallServices, Engine, ForeignHost, ScopeServices, TurnScope};
use nerve_extensions::host::store::ExtensionStore;
use nerve_extensions::host::{ExtensionModels, ExtensionState, HostPorts, tool_definition};
use nerve_extensions::imagegen::ImageGeneration;
use nerve_extensions::mcp::catalog::{Catalog as McpCatalog, Project};
use nerve_extensions::mcp::hub::{Hub, McpRun};
use nerve_extensions::mcp::names::ServerNames;
use nerve_extensions::mcp::secrets::McpSecrets;
use nerve_extensions::mcp::service::Service;
use nerve_extensions::personal::Panels;
use nerve_extensions::quick::{LibrarySources, Registry};
use nerve_extensions::runtime::ports::RunPorts;
use nerve_extensions::runtime::{RuntimeServices, WebServices};
use nerve_extensions::{RegistrySource, Scanner};
use nerve_net::{NetworkSettings, UrlGuard};
use nerve_pi::accounts::service::AccountsService;
use nerve_storage::secrets::SecretStore;
use nerve_tools::catalog::Catalog as ToolCatalog;
use nerve_tools::compat_js::{CompatBundle, HtmlHost, PolicyHost};
use nerve_tools::exec::FileQueue;
use serde_json::{Map, Value};

use self::accounts::Accounts;
use self::broker::{Broker, ExtensionStatus};
use self::trust::Trust;
use super::facts::Facts;
use crate::effects::Effects;

pub use self::accounts::{Kinds, Tests};
pub use self::mcp::McpResources;
use self::models::ProjectModels;
pub use self::models::{CodexSignIn, ModelSources};
pub use self::resources::{ExtensionResources, McpServerResources};
pub use self::reviews::{ExtensionReview, McpServerReview};
pub use self::runtimes::Runtimes;

/// Adds what other areas give a script: the configuration and launch namespaces. The value is
/// the agent settings the call runs with.
pub type RunPortsSource = Arc<dyn Fn(&HostCall, &Value, &mut RunPorts) + Send + Sync>;

/// What the pieces of this area are built from.
pub struct Parts<'a> {
    pub home: &'a Path,
    /// The sandbox assets; the vendored script libraries are under `libraries`.
    pub assets: &'a Path,
    pub facts: Arc<Facts>,
    pub files: Files,
    pub tools: Arc<ToolCatalog>,
    pub bundle: &'a CompatBundle,
    /// The queue of the file tools.
    pub file_queue: FileQueue,
    pub captures: Arc<OnceLock<Captures>>,
}

#[derive(Clone)]
pub struct Extensions {
    pub catalog: Arc<Catalog>,
    pub engine: Arc<Engine>,
    pub settings: ExtensionSettings,
    pub host: Arc<Host>,
    pub mcp: Arc<Hub>,
    pub mcp_names: Arc<ServerNames>,
    mcp_service: OnceLock<Arc<Service>>,
    panels: OnceLock<Arc<Panels>>,
    mcp_catalog: McpCatalog,
    pub(crate) trust: TrustStore,
    home: PathBuf,
    pub(crate) effects: OnceLock<std::sync::Weak<Effects>>,
}

/// What a project's extensions act through.
pub struct Host {
    catalog: Arc<Catalog>,
    tools: Arc<ToolCatalog>,
    facts: Arc<Facts>,
    settings: ExtensionSettings,
    store: Arc<ExtensionStore>,
    captures: Arc<OnceLock<Captures>>,
    permissions: OnceLock<Arc<dyn Permissions>>,
    accounts: OnceLock<Arc<AccountsService>>,
    engine: OnceLock<std::sync::Weak<Engine>>,
    run_ports: Mutex<Vec<RunPortsSource>>,
    agents: OnceLock<AgentService>,
    mcp: Arc<Hub>,
    models: OnceLock<Arc<ModelSources>>,
}

struct Libraries(PathBuf);

impl LibrarySources for Libraries {
    fn source(&self, file: &str) -> Result<String, String> {
        std::fs::read_to_string(self.0.join(file))
            .map_err(|error| format!("The library {file} cannot be read: {error}"))
    }
}

/// `resolution.extensions[id]` as the host reads it.
fn state_of(resolution: &Value, id: &str) -> Option<ExtensionState> {
    let extension = resolution["extensions"].get(id)?;
    let fields = extension["fields"].as_object();
    let settings = fields
        .into_iter()
        .flatten()
        .filter(|(_, field)| field["visible"] == true)
        .filter_map(|(key, field)| Some((key.clone(), field.get("value")?.clone())))
        .collect();
    Some(ExtensionState {
        enabled: extension["enabled"]["value"] == true,
        settings,
    })
}

impl Extensions {
    pub fn new(parts: Parts<'_>) -> anyhow::Result<Self> {
        let trust = Arc::new(Trust {
            store: parts.files.trust.clone(),
            facts: parts.facts.clone(),
        });
        let catalog = Catalog::new(Some(InstalledSources {
            user_root: parts.home.join("agent").join("extensions"),
            version: crate::lifecycle::VERSION.to_owned(),
            trust,
        }))
        .map_err(anyhow::Error::msg)
        .context("the built-in extensions cannot be loaded")?;
        let catalog = Arc::new(catalog);
        let settings = ExtensionSettings::new(parts.files.clone(), catalog.clone());
        let facts = parts.facts.clone();
        let store = Arc::new(ExtensionStore::new(
            parts.home.join("data").join("extension-store"),
            move |id| facts.project(id).is_some(),
        ));
        let mcp_catalog = McpCatalog {
            home: parts.home.to_owned(),
            trust: Arc::new(mcp::McpTrust(parts.files.trust.clone())),
        };
        let mcp_names = Arc::new(ServerNames::new(mcp_catalog.clone(), parts.facts.clone()));
        let hub = Hub::new(
            crate::lifecycle::VERSION.to_owned(),
            mcp_catalog.clone(),
            McpSecrets(Arc::new(SecretStore::new(parts.home))),
            parts.home.join("cache").join("mcp"),
        );
        let host = Arc::new(Host {
            catalog: catalog.clone(),
            tools: parts.tools.clone(),
            facts: parts.facts,
            settings: settings.clone(),
            store,
            captures: parts.captures,
            permissions: OnceLock::new(),
            accounts: OnceLock::new(),
            engine: OnceLock::new(),
            run_ports: Mutex::default(),
            agents: OnceLock::new(),
            mcp: hub.clone(),
            models: OnceLock::new(),
        });
        let runtime = RuntimeServices {
            files: parts.file_queue,
            libraries: PolicyHost::start(parts.bundle.clone())
                .context("cannot start the script library thread")?,
            web: WebServices {
                guard: UrlGuard::default(),
                network: NetworkSettings::process(),
                html: HtmlHost::new(parts.bundle.clone()),
                allow_private_network: false,
            },
        };
        let engine = Arc::new(Engine {
            catalog: catalog.clone(),
            runtime,
            libraries: Arc::new(Libraries(parts.assets.join("libraries"))),
            host: host.clone(),
        });
        let _ = host.engine.set(Arc::downgrade(&engine));
        // Listed before the built-in extensions' tools, as clients see them.
        parts.tools.register(
            nerve_extensions::host::quick_script_definition().map_err(anyhow::Error::msg)?,
        )?;
        for definition in builtin_tools(&catalog)? {
            // Some built-in tools are already in the core catalog.
            if parts.tools.definition(&definition.name, None).is_none() {
                parts.tools.register(definition)?;
            }
        }
        Ok(Self {
            catalog,
            engine,
            settings,
            host,
            mcp: hub,
            mcp_names,
            mcp_service: OnceLock::new(),
            panels: OnceLock::new(),
            mcp_catalog,
            trust: parts.files.trust.clone(),
            home: parts.home.to_owned(),
            effects: OnceLock::new(),
        })
    }

    /// The risk scan of `quick_script` code for the permission source.
    pub fn scanner(&self) -> Scanner {
        Scanner(Arc::new(Registries(self.engine.clone())))
    }

    pub fn bind_permissions(&self, permissions: Arc<dyn Permissions>) {
        let _ = self.host.permissions.set(permissions);
    }

    pub fn bind_accounts(&self, accounts: Arc<AccountsService>) {
        let _ = self.host.accounts.set(accounts);
    }

    pub fn bind_agents(&self, agents: AgentService) {
        let _ = self.host.agents.set(agents);
    }

    pub fn mcp_service(&self) -> Option<Arc<Service>> {
        self.mcp_service.get().cloned()
    }

    /// The panels of personal extensions, once clients can be told about them.
    pub fn panels(&self) -> Option<Arc<Panels>> {
        self.panels.get().cloned()
    }

    /// Removes what belongs to a deleted project.
    pub async fn project_deleted(&self, project_id: &str) {
        if let Some(panels) = self.panels.get() {
            panels.project_deleted(project_id);
        }
        if let Err(error) = self.host.store.delete_project(project_id).await {
            tracing::warn!(%error, "a project's extension data was not removed");
        }
        if let Err(error) = self.mcp.secrets().delete_project(project_id).await {
            tracing::warn!(%error, "a project's MCP secrets were not removed");
        }
    }

    pub fn bind_models(&self, models: ModelSources) {
        let _ = self.host.models.set(Arc::new(models));
    }

    pub fn bind_images(&self, auth: CodexSignIn) {
        if let Some(models) = self.host.models.get() {
            let images = ImageGeneration::new(Arc::new(auth), NetworkSettings::process());
            let _ = models.images.set(images);
        }
    }

    /// The image models the settings page of the extensions offers.
    pub async fn image_models(&self) -> Vec<ExtensionsGetResultImageModelsItem> {
        match self
            .host
            .models
            .get()
            .and_then(|models| models.images.get())
        {
            Some(images) => images.list_models().await,
            None => Vec::new(),
        }
    }

    /// Every owner of a namespace adds its own source.
    pub fn bind_run_ports(&self, source: RunPortsSource) {
        let mut sources = self
            .host
            .run_ports
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        sources.push(source);
    }

    /// Composes the user's and every project's extensions, so that their settings, account
    /// kinds and direct tools are known before the first request.
    pub async fn warm(&self) {
        self.host.publish(None).await;
        for project in self.host.facts.projects() {
            self.host.publish(Some(Path::new(&project.directory))).await;
        }
    }
}

fn builtin_tools(catalog: &Catalog) -> anyhow::Result<Vec<nerve_tools::catalog::ToolDefinition>> {
    let mut definitions = Vec::new();
    for extension in catalog.known() {
        for tool in &extension.tools {
            definitions.push(tool_definition(&extension, tool).map_err(anyhow::Error::msg)?);
        }
    }
    Ok(definitions)
}

struct Registries(Arc<Engine>);

#[async_trait]
impl RegistrySource for Registries {
    async fn registry(&self, project_dir: &Path) -> Result<Arc<Registry>, String> {
        self.0.registry(Some(project_dir)).await
    }
}

impl Host {
    /// Puts the direct tools of a project's installed extensions into the tool catalog.
    async fn publish(&self, project_dir: Option<&Path>) {
        let composed = self.catalog.compose(project_dir).await;
        let mut definitions = Vec::new();
        for extension in composed.extensions.iter().filter(|e| !e.builtin()) {
            for tool in &extension.tools {
                match tool_definition(extension, tool) {
                    Ok(definition) => definitions.push(definition),
                    Err(error) => tracing::warn!(%error, "an extension tool cannot be offered"),
                }
            }
        }
        let key = project_dir.map(|dir| dir.to_string_lossy().into_owned());
        self.tools
            .set_scoped(key.as_deref().unwrap_or_default(), definitions);
    }

    fn accounts(&self) -> Result<Arc<AccountsService>, String> {
        let accounts = self.accounts.get().cloned();
        accounts.ok_or_else(|| "The accounts are not ready yet.".to_owned())
    }

    /// The ports of one resolution at a project.
    fn scope(&self, project_id: &str, resolution: Value) -> Result<ScopeServices, String> {
        let resolution = Arc::new(resolution);
        let settings = resolution.clone();
        let ports = HostPorts {
            settings: Arc::new(move |id: &str| {
                state_of(&settings, id).map_or_else(Map::new, |state| state.settings)
            }),
            accounts: Arc::new(Accounts {
                service: self.accounts()?,
                project_id: Some(project_id.to_owned()),
                resolution: resolution.clone(),
            }),
            models: self.models.get().map(|sources| {
                Arc::new(ProjectModels {
                    sources: sources.clone(),
                    project_id: project_id.to_owned(),
                }) as Arc<dyn ExtensionModels>
            }),
            store: Some((self.store.clone(), project_id.to_owned())),
        };
        Ok(ScopeServices {
            ports,
            state: Arc::new(move |id: &str| state_of(&resolution, id)),
            mcp: false,
        })
    }

    /// The agent settings of a call: those of its request, else the current ones.
    async fn agent_settings(&self, call: &HostCall) -> Result<Value, String> {
        if let Some(id) = &call.capture_id {
            let captured = self.captures.get().and_then(|captures| captures.get(id));
            return captured
                .map(|capture| capture.settings.clone())
                .ok_or_else(|| "missing-request-capture".to_owned());
        }
        let Some(agents) = self.agents.get() else {
            return Ok(Value::Null);
        };
        let captured = agents.capture_effective(&call.conversation_id).await;
        Ok(match captured.map_err(|error| error.to_string())?.view {
            Effective::Available { resolution, .. } => resolution.settings,
            _ => Value::Null,
        })
    }

    /// The extension resolution of a call: the one its request was built with, else now.
    async fn resolution(&self, call: &HostCall, project_id: &str) -> Result<Value, String> {
        let captures = self.captures.get();
        if let Some(id) = &call.capture_id {
            let captured = captures.and_then(|captures| captures.get(id));
            return match captured {
                Some(capture) if capture.conversation_id == call.conversation_id => {
                    Ok(capture.extensions.clone())
                }
                _ => Err("missing-request-capture".to_owned()),
            };
        }
        let context = SettingsContext {
            child: false,
            project_id: Some(project_id.to_owned()),
            conversation_id: Some(call.conversation_id.clone()),
            applied_profile: None,
        };
        if let Some(captures) = captures {
            let resolved = captures
                .execution(
                    Some(&call.conversation_id),
                    project_id,
                    &call.cwd,
                    &Value::Null,
                    false,
                )
                .await;
            return resolved
                .map(|(extensions, _)| extensions)
                .map_err(|error| error.to_string());
        }
        self.settings
            .resolve(&context, UpTo::Conversation)
            .await
            .map(|resolution| resolution.to_json())
            .map_err(|error| error.to_string())
    }
}

#[async_trait]
impl ForeignHost for Host {
    async fn turn(&self, scope: TurnScope<'_>) -> Result<ScopeServices, String> {
        self.publish(Some(scope.project_dir)).await;
        let run = McpRun {
            project: Some(Project {
                id: scope.project_id.to_owned(),
                directory: scope.project_dir.to_owned(),
            }),
            project_directory: scope.project_dir.to_owned(),
            enablement: mcp::enablement_of(&scope.settings),
        };
        let mcp = self.mcp.has_enabled_servers(&run).await;
        let mut services = self.scope(scope.project_id, scope.extensions.clone())?;
        services.mcp = mcp;
        Ok(services)
    }

    async fn call(&self, call: &HostCall, approved_by_user: bool) -> Result<CallServices, String> {
        let conversation = nerve_config::ports::ConversationFacts::conversation(
            self.facts.as_ref(),
            &call.conversation_id,
        )
        .await
        .map_err(|error| error.0)?
        .ok_or("Conversation context not found")?;
        let project_id = conversation.project_id;
        let resolution = self.resolution(call, &project_id).await?;
        let engine = self
            .engine
            .get()
            .and_then(std::sync::Weak::upgrade)
            .ok_or("The script engine is stopped.")?;
        let permissions = self
            .permissions
            .get()
            .cloned()
            .ok_or("Permissions are not ready yet.")?;
        let project_dir = PathBuf::from(&call.project_dir);
        let authorizer = Broker::new(
            engine,
            permissions,
            self.tools.clone(),
            call,
            approved_by_user,
        )
        .await?;
        let states = resolution.clone();
        let enablement = match (self.captures.get(), self.agents.get()) {
            (Some(captures), _) if call.capture_id.is_some() => call
                .capture_id
                .as_deref()
                .and_then(|id| captures.get(id))
                .map(|capture| mcp::enablement_of(&capture.settings))
                .unwrap_or_default(),
            (_, Some(agents)) => mcp::conversation_enablement(agents, &call.conversation_id).await,
            _ => Default::default(),
        };
        let agent = self.mcp.agent(McpRun {
            project: Some(Project {
                id: project_id.clone(),
                directory: project_dir.clone(),
            }),
            project_directory: project_dir.clone(),
            enablement,
        });
        let mut run_ports = RunPorts::default();
        run_ports.mcp = Some(agent);
        run_ports.extensions = Some(Arc::new(ExtensionStatus {
            catalog: self.catalog.clone(),
            project_dir,
            resolution: states,
        }));
        let sources = self
            .run_ports
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let agent_settings = self.agent_settings(call).await?;
        for source in &sources {
            source(call, &agent_settings, &mut run_ports);
        }
        Ok(CallServices {
            scope: self.scope(&project_id, resolution)?,
            run_ports,
            authorizer: Arc::new(authorizer),
        })
    }
}
