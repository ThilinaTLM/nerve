//! Builds the permission and tool ports of the engine: area 04's permission source over
//! the policy of `nerve-tools`, its tool host and the background commands.

use std::path::Path;
use std::sync::Arc;

use anyhow::Context;
use nerve_config::agent::documents::Files;
use nerve_config::agent::service::AgentService;
use nerve_config::paths::ConfigPaths;
use nerve_config::permissions::{PermissionDependencies, PermissionSource};
use nerve_config::project::ProjectMigration;
use nerve_config::trust::TrustStore;
use nerve_core::ports::{Permissions, Processes, ToolHost};
use nerve_net::{NetworkSettings, UrlGuard};
use nerve_storage::db::Db;
use nerve_tools::catalog::Catalog;
use nerve_tools::compat_js::{CompatBundle, HtmlHost, PolicyHost};
use nerve_tools::exec::FileQueue;
use nerve_tools::host::{EngineHost, HostServices};

use super::facts::{CatalogTools, Facts, NoResources};
use super::permissions::SourcePermissions;
use super::policy::{NoScripts, ToolsPolicy};
use super::tools::{Commands, ConversationSettings, NoForeignTools};
use crate::assets::Assets;

pub struct ToolPorts {
    pub permissions: Arc<dyn Permissions>,
    pub host: Arc<dyn ToolHost>,
    pub processes: Arc<dyn Processes>,
}

pub async fn tool_ports(
    assets: &Assets,
    home: &Path,
    db: Db,
    catalog: Arc<Catalog>,
    policy_thread: PolicyHost,
) -> anyhow::Result<ToolPorts> {
    let directory = assets.sandbox();
    let bundle = CompatBundle::load(&directory)
        .with_context(|| format!("cannot read the sandbox in {}", directory.display()))?;
    let facts = Arc::new(Facts::new(db.clone()));
    facts.refresh().await.map_err(anyhow::Error::msg)?;
    let trust = TrustStore::load(db)
        .await
        .context("cannot read the trusted resources")?;
    let files = Files {
        paths: ConfigPaths::new(home),
        projects: facts.clone(),
        migrations: ProjectMigration::new(home, Some(trust.clone())),
        trust,
    };
    let agents = AgentService::new(files.clone(), Arc::new(NoResources), facts.clone());
    let source = PermissionSource::new(PermissionDependencies {
        files,
        agents: agents.clone(),
        conversations: facts.clone(),
        engine: Arc::new(ToolsPolicy {
            catalog: catalog.clone(),
            host: policy_thread,
        }),
        scanner: Arc::new(NoScripts),
        tools: Arc::new(CatalogTools(catalog.clone())),
        request_generations: Arc::new(|_| None),
    });
    let commands = Commands::default();
    let host = EngineHost::new(HostServices {
        catalog,
        files: FileQueue::default(),
        // A thread of its own: diffs do not wait behind permission checks.
        libraries: PolicyHost::start(bundle.clone()).context("cannot start the diff thread")?,
        html: HtmlHost::new(bundle),
        guard: UrlGuard::default(),
        network: NetworkSettings::process(),
        settings: Arc::new(ConversationSettings {
            agents,
            facts: facts.clone(),
        }),
        shell: Arc::new(commands.clone()),
        foreign: Arc::new(NoForeignTools),
    });
    Ok(ToolPorts {
        permissions: Arc::new(SourcePermissions { source, facts }),
        host: Arc::new(host),
        processes: Arc::new(commands),
    })
}
