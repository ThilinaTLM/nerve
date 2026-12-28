//! Builds the permission and tool ports of the engine: `nerve-config`'s permission source over
//! the policy of `nerve-tools`, its tool host and the background commands.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use anyhow::Context;
use nerve_config::agent::documents::Files;
use nerve_config::agent::resources::ResourceSource;
use nerve_config::agent::service::AgentService;
use nerve_config::capture::{Captures, SkillSources};
use nerve_config::paths::ConfigPaths;
use nerve_config::permissions::{
    PermissionDependencies, PermissionSource, trust_shipped_user_overlay,
};
use nerve_config::project::ProjectMigration;
use nerve_config::trust::TrustStore;
use nerve_core::ports::{Permissions, Processes, ToolHost};
use nerve_net::{NetworkSettings, UrlGuard};
use nerve_storage::db::Db;
use nerve_tools::catalog::Catalog;
use nerve_tools::compat_js::{CompatBundle, HtmlHost, PolicyHost};
use nerve_tools::exec::FileQueue;
use nerve_tools::host::{CommandSlots, EngineHost, HostServices};

use super::extensions::{Extensions, McpResources, Parts};
use super::facts::{CatalogTools, Facts};
use super::permissions::SourcePermissions;
use super::policy::ToolsPolicy;
use super::resources::SkillResources;
use super::tools::{Commands, ConversationSettings, CredentialEpoch};
use crate::assets::Assets;

pub struct ToolPorts {
    pub captures: Arc<OnceLock<Captures>>,
    /// Filled once the skill catalogs are loaded; settings list their skills.
    pub skills: Arc<OnceLock<SkillSources>>,
    /// What the agent configuration shares with permissions and tools.
    pub agents: AgentService,
    pub files: Files,
    pub facts: Arc<Facts>,
    pub source: PermissionSource,
    pub permissions: Arc<dyn Permissions>,
    pub host: Arc<dyn ToolHost>,
    pub processes: Arc<dyn Processes>,
    pub extensions: Extensions,
}

/// The user overlay as Nerve first writes it.
const SHIPPED_OVERLAY: &[u8] = b"{\n  \"schemaVersion\": 2,\n  \"overlays\": []\n}\n";

#[allow(clippy::too_many_arguments)]
pub async fn tool_ports(
    assets: &Assets,
    home: &Path,
    db: Db,
    catalog: Arc<Catalog>,
    policy_thread: PolicyHost,
    resources: Arc<dyn ResourceSource>,
    credential_epoch: CredentialEpoch,
    command_slots: CommandSlots,
) -> anyhow::Result<ToolPorts> {
    let directory = assets.sandbox();
    let bundle = CompatBundle::load(&directory)
        .with_context(|| format!("cannot read the sandbox in {}", directory.display()))?;
    let facts = Arc::new(Facts::new(db.clone()));
    facts.refresh().await.map_err(anyhow::Error::msg)?;
    let trust = TrustStore::load(db)
        .await
        .context("cannot read the trusted resources")?;
    // The overlay Nerve creates on first start holds no rules; it is trusted from the start.
    trust_shipped_user_overlay(
        &trust,
        &home.join("config").join("permissions.json"),
        SHIPPED_OVERLAY,
    )
    .await
    .context("cannot trust the shipped permission overlay")?;
    let files = Files {
        paths: ConfigPaths::new(home),
        projects: facts.clone(),
        migrations: ProjectMigration::new(home, Some(trust.clone())),
        trust,
    };
    // Set once the configuration, which needs the source, is built.
    let captures: Arc<OnceLock<Captures>> = Arc::default();
    let file_queue = FileQueue::default();
    let extensions = Extensions::new(Parts {
        home,
        assets: &directory,
        facts: facts.clone(),
        files: files.clone(),
        tools: catalog.clone(),
        bundle: &bundle,
        file_queue: file_queue.clone(),
        captures: captures.clone(),
    })?;
    let resources = Arc::new(McpResources {
        inner: resources,
        names: extensions.mcp_names.clone(),
        facts: facts.clone(),
    });
    let shipped: Arc<OnceLock<SkillSources>> = Arc::default();
    let resources = Arc::new(SkillResources {
        inner: resources,
        facts: facts.clone(),
        home: files.paths.home.clone(),
        user_home: files.paths.user_home.clone(),
        shipped: shipped.clone(),
        files: Default::default(),
        changed: Default::default(),
    });
    let agents = AgentService::new(files.clone(), resources, facts.clone());
    extensions.bind_agents(agents.clone());
    let source = PermissionSource::new(PermissionDependencies {
        files: files.clone(),
        agents: agents.clone(),
        conversations: facts.clone(),
        engine: Arc::new(ToolsPolicy {
            catalog: catalog.clone(),
            host: policy_thread,
        }),
        scanner: Arc::new(extensions.scanner()),
        tools: Arc::new(CatalogTools(catalog.clone())),
        request_generations: {
            let captures = captures.clone();
            Arc::new(move |id| Some(captures.get()?.get(id)?.generations.clone()))
        },
    });
    let commands = Commands::default();
    let host = EngineHost::new(HostServices {
        commands: command_slots,
        catalog,
        files: file_queue,
        // A thread of its own: diffs do not wait behind permission checks.
        libraries: PolicyHost::start(bundle.clone()).context("cannot start the diff thread")?,
        html: HtmlHost::new(bundle),
        guard: UrlGuard::default(),
        network: NetworkSettings::process(),
        settings: Arc::new(ConversationSettings {
            agents: agents.clone(),
            facts: facts.clone(),
            captures: captures.clone(),
            extensions: extensions.host.clone(),
            paths: ConfigPaths::new(home),
            credential_epoch,
        }),
        shell: Arc::new(commands.clone()),
        foreign: extensions.engine.clone(),
    });
    let permissions: Arc<dyn Permissions> = Arc::new(SourcePermissions {
        source: source.clone(),
        facts: facts.clone(),
    });
    extensions.bind_permissions(permissions.clone());
    Ok(ToolPorts {
        extensions,
        agents,
        captures,
        skills: shipped,
        files,
        source: source.clone(),
        facts: facts.clone(),
        permissions,
        host: Arc::new(host),
        processes: Arc::new(commands),
    })
}
