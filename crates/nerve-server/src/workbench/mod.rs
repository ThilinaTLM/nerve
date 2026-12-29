//! The workbench services: launches, completions, prompt suggestions and
//! templates, voice,
//! packs and maintenance. How they are built, what connects them to the rest of the
//! server and what stops with it.

mod completions;
mod launches;
mod maintenance;
mod projects;
mod suggestions;
mod templates;
mod voice;
pub use projects::CachedProjects;

pub use self::suggestions::SuggestionResources;
pub use self::templates::TemplateResources;
pub use launches::LaunchResources;

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use axum::Router;
use nerve_config::capture::SkillSources;
use nerve_config::home::HomeSettings;
use nerve_config::project::ProjectMigration;
use nerve_config::trust::TrustStore;
use nerve_contracts::{ApiError, Project};
use nerve_core::Engine;
use nerve_pi::credentials::{CredentialStore, ProviderCredentials};
use nerve_protocol::ports::{NoticeSink as _, OperationRegistry, RegisterError};
use nerve_storage::db::{Db, DbError};
use nerve_workspace::ServiceError;
use nerve_workspace::activity::Activities;
use nerve_workspace::completions::{Cause, CompletionService};
use nerve_workspace::files::search::PathIndexes;
use nerve_workspace::git::GitService;
use nerve_workspace::git::pr_sync::PrSyncService;
use nerve_workspace::launches::Launches;
use nerve_workspace::maintenance::Maintenance;
use nerve_workspace::ports::{Notices, Projects};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::runtime::Handle;

use crate::adapters::extensions::Extensions;
use crate::effects::Effects;
use crate::ws::hub::Hub;

/// Makes the sources that a change concerns stale, before clients hear of the change.
#[derive(Clone, Default)]
pub struct Causes {
    completions: Arc<OnceLock<CompletionService>>,
    indexes: PathIndexes,
}

impl Causes {
    /// The notices of every producer that completions depend on go through this.
    pub fn notices(&self, hub: Arc<Hub>) -> Arc<dyn Notices> {
        Arc::new(CauseNotices {
            hub,
            causes: self.clone(),
        })
    }

    /// The path indexes of `@` completions and file search. The monitor applies what
    /// changed to them.
    pub fn path_indexes(&self) -> PathIndexes {
        self.indexes.clone()
    }

    fn observe(&self, kind: &str, data: &Value) {
        let project_id = data["projectId"]
            .as_str()
            .or_else(|| data["launch"]["projectId"].as_str())
            .map(str::to_owned);
        let cause = match kind {
            "filesystem.project.changed" => Cause::FilesChanged {
                project_id,
                uncertain: data["refreshCause"] == "uncertain_poll",
            },
            "github.pr.changed" => Cause::PullRequestsChanged { project_id },
            "launch.output" => return,
            kind if kind.starts_with("launch.") => Cause::LaunchesChanged { project_id },
            kind if kind.starts_with("launchCatalog.") => {
                Cause::LaunchDefinitionsChanged { project_id }
            }
            _ => return,
        };
        if let Some(completions) = self.completions.get() {
            completions.invalidate(cause);
        }
    }
}

struct CauseNotices {
    hub: Arc<Hub>,
    causes: Causes,
}

impl Notices for CauseNotices {
    fn publish(&self, kind: &str, data: Value) {
        self.causes.observe(kind, &data);
        self.hub.publish(kind, data);
    }

    fn publish_ephemeral(&self, kind: &str, data: Value) {
        self.publish(kind, data);
    }
}

fn failed(error: ServiceError) -> ApiError {
    let mut api = ApiError::new(error.status, error.code, error.message);
    api.retryable = error.retryable;
    api.details = error.details.and_then(|details| match *details {
        Value::Object(map) => Some(Box::new(map)),
        _ => None,
    });
    api
}

fn shaped<T: DeserializeOwned>(value: impl serde::Serialize) -> Result<T, ApiError> {
    serde_json::to_value(value)
        .and_then(serde_json::from_value)
        .map_err(|error| ApiError::internal(error.to_string()))
}

fn internal(error: impl std::fmt::Display) -> ServiceError {
    ServiceError::internal(error.to_string())
}

/// One read of the database for a synchronous port.
fn read<T: Send + 'static>(
    db: &Db,
    job: impl FnOnce(&nerve_storage::db::Session) -> Result<T, ServiceError> + Send + 'static,
) -> Result<T, ServiceError> {
    // Waits here for the database thread: a thread per read cost each search more than
    // the read. Unconstrained, or a task out of budget would never see the reply.
    let call = db.call(move |session| Ok::<_, DbError>(job(session)));
    futures::executor::block_on(tokio::task::unconstrained(call)).map_err(internal)?
}

pub struct Dependencies<'a> {
    pub home: PathBuf,
    pub db: Db,
    pub engine: Engine,
    pub hub: Arc<Hub>,
    pub effects: Arc<Effects>,
    pub causes: Causes,
    pub notices: Arc<dyn Notices>,
    pub activities: Activities,
    pub settings: HomeSettings,
    pub git: GitService,
    pub pr_sync: PrSyncService,
    pub agents: nerve_config::agent::service::AgentService,
    /// The projects the configuration service reads from memory.
    pub facts: Arc<crate::adapters::facts::Facts>,
    pub trust: TrustStore,
    pub projects_migration: ProjectMigration,
    pub skills: SkillSources,
    pub tools: Vec<(String, String)>,
    pub extensions: &'a Extensions,
    pub credential_store: Arc<CredentialStore>,
    pub credentials: Arc<ProviderCredentials>,
    pub projects: Arc<dyn Projects>,
    pub maintenance: Maintenance,
    pub suggestion_resources: SuggestionResources,
    pub template_resources: TemplateResources,
    pub launch_resources: LaunchResources,
}

pub struct Workbench {
    launches: launches::Started,
    completions: CompletionService,
    voice: voice::Voice,
    activities: Activities,
    indexes: PathIndexes,
}

impl Workbench {
    /// Builds the services, registers their operations and connects their causes.
    /// [`Workbench::load`] then reads what is on disk.
    pub fn start(
        registry: &mut dyn OperationRegistry,
        dependencies: Dependencies<'_>,
    ) -> anyhow::Result<Workbench> {
        let launches = launches::start(registry, &dependencies)?;
        let completions = completions::start(registry, &dependencies, &launches)?;
        let _ = dependencies.causes.completions.set(completions.clone());
        suggestions::register(registry, &dependencies)?;
        templates::register(registry, &dependencies)?;
        let voice = voice::start(registry, &dependencies)?;
        maintenance::register(registry, &dependencies.maintenance)?;
        couple(&dependencies, &completions, &voice);
        Ok(Workbench {
            launches,
            completions,
            voice,
            activities: dependencies.activities.clone(),
            indexes: dependencies.causes.indexes.clone(),
        })
    }

    /// Settles the logs of earlier runs and finds the installed packs.
    pub async fn load(&self) {
        self.launches.launches().reconcile_logs().await;
        self.voice.scan().await;
    }

    pub fn launches(&self) -> Launches {
        self.launches.launches().clone()
    }

    /// The speech and transcription routes and the launch logs.
    pub fn routes(&self) -> Router {
        voice::router(&self.voice).merge(launches::router(&self.launches))
    }

    /// Producers stop before what they read through.
    pub async fn shutdown(&self) {
        self.voice.shutdown().await;
        self.completions.close().await;
        self.launches.shutdown().await;
        self.indexes.close_all();
    }

    pub fn dispose_activities(&self) {
        self.activities.dispose();
    }
}

/// The causes that do not arrive as notices of a producer.
fn couple(dependencies: &Dependencies<'_>, completions: &CompletionService, voice: &voice::Voice) {
    let runtime = Handle::current();
    let reconcile = voice.reconcile_on_sign_in();
    dependencies
        .effects
        .bind_completions(completions.clone(), reconcile);
    dependencies
        .effects
        .bind_voice_settings(voice.reconcile_on_save());
    let (held, handle) = (completions.clone(), runtime.clone());
    dependencies.git.on_remote_cache_changed(move |change| {
        let project_id = Some(change.project_id.clone());
        let cause = match change.source {
            "issues" => Cause::IssuesChanged { project_id },
            _ => Cause::PullRequestsChanged { project_id },
        };
        let completions = held.clone();
        handle.spawn(async move { completions.invalidate(cause) });
    });
    let held = completions.clone();
    dependencies.hub.on_child_summary(move |summary| {
        let Some(parent) = &summary.parent_conversation_id else {
            return;
        };
        let scope = nerve_contracts::CompletionScope {
            project_id: summary.project_id.clone(),
            conversation_id: Some(parent.clone()),
        };
        let completions = held.clone();
        runtime.spawn(async move {
            completions.invalidate(Cause::SubagentsChanged(Some(scope)));
        });
    });
}

fn found_project(projects: &dyn Projects, id: &str) -> Result<Project, ServiceError> {
    projects
        .get(id)
        .ok_or_else(|| ServiceError::internal(format!("Project not found: {id}")))
}

fn ok() -> Value {
    json!({ "ok": true })
}

type Registered = Result<(), RegisterError>;
