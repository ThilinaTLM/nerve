//! The operations of `nerve-config`: settings, agent configuration and profiles, permission
//! rules, skills, configuration review and project configuration. Results are built in
//! their wire shapes by `nerve-config`; this module only reads the params.

use nerve_compat::json::WholeNumber as _;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use futures::FutureExt;
use futures::future::BoxFuture;
use nerve_config::agent::creation::{ChildPermission as _, Creation};
use nerve_config::agent::documents::{DocumentTarget, Target};
use nerve_config::agent::repair::RepairApply;
use nerve_config::agent::service::{AgentService, Domain, ServiceEvent};
use nerve_config::capture::SkillSources;
use nerve_config::home::HomeSettings;
use nerve_config::home::application::{
    ResolveOptions, assert_application_editable, resolve_application_configuration,
};
use nerve_config::home::resources::HostFacts;
use nerve_config::permissions::{PermissionSource, RuleTarget};
use nerve_config::project::Project;
use nerve_config::resources::{
    AgentResources, PermissionResources, ResourceContext, ResourceProvider, ResourceRegistry,
    SkillResources, needs_attention, reload_target,
};
use nerve_config::review::ReviewSource;
use nerve_config::review::{ReviewService, ReviewTarget};
use nerve_config::skills::discovery::{
    Catalogs, available_skills, project_skill_review, skill_roots_in,
};
use nerve_contracts::operations::*;
use nerve_contracts::{
    ApiError, ApplicationConfigurationSnapshot, ApplicationSettingsPatch, Operation,
};
use nerve_core::Engine;
use nerve_protocol::ports::{NoticeSink, OperationRegistry, RegisterError, read_params};
use nerve_tools::catalog::Catalog;
use serde_json::{Value, json};

use crate::adapters::accounts::ProviderSettings;
use crate::adapters::configuration::AgentConfiguration;
use crate::adapters::configuration_agent::{ConfigurationView, ConversationConfiguration};
use crate::adapters::extensions::Extensions;
use crate::adapters::facts::Facts;
use crate::adapters::models::Catalogue;
use crate::config;
use crate::effects::Effects;
use crate::ws::hub::Hub;

pub struct ConfigOperations {
    pub agents: AgentService,
    pub creation: Arc<Creation>,
    pub permissions: PermissionSource,
    pub facts: Arc<Facts>,
    pub settings: HomeSettings,
    pub application: Application,
    pub review: ReviewService,
    pub resources: Arc<ResourceRegistry>,
    pub skills: SkillSources,
    pub hub: Arc<Hub>,
    pub effects: Arc<Effects>,
}

/// The resolved application configuration of this run.
pub struct Application {
    env: HashMap<String, String>,
    argv: Vec<String>,
    data_dir: String,
    active: Mutex<Option<ApplicationConfigurationSnapshot>>,
}

impl Application {
    pub fn new(home: &std::path::Path) -> Self {
        Self {
            env: std::env::vars_os()
                .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
                .collect(),
            argv: std::env::args().skip(1).collect(),
            data_dir: home.to_string_lossy().into_owned(),
            active: Mutex::default(),
        }
    }

    fn active(&self) -> Option<ApplicationConfigurationSnapshot> {
        let active = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        active.clone()
    }

    /// Resolves the saved settings against the overrides of this process.
    pub fn resolve(
        &self,
        settings: &HomeSettings,
    ) -> nerve_config::Result<ApplicationConfigurationSnapshot> {
        let settings = settings.current().settings()?;
        let active = self.active();
        let resolved = resolve_application_configuration(ResolveOptions {
            settings: &settings,
            env: &self.env,
            argv: &self.argv,
            data_dir: &self.data_dir,
            platform: config::platform(),
            packaged: None,
            active: active.as_ref(),
            host: HostFacts::detect(),
            peers: &config::check_peers,
        })?;
        let mut slot = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        *slot = Some(resolved.snapshot.clone());
        Ok(resolved.snapshot)
    }
}

type Reply = Result<Value, ApiError>;

fn failed(error: impl std::fmt::Display) -> ApiError {
    ApiError::internal(error.to_string())
}

fn text<'a>(params: &'a Value, key: &str) -> &'a str {
    params[key].as_str().unwrap_or_default()
}

fn optional<'a>(params: &'a Value, key: &str) -> Option<&'a str> {
    params[key].as_str()
}

/// The params without the fields that address the document.
fn without(mut params: Value, keys: &[&str]) -> Value {
    if let Some(object) = params.as_object_mut() {
        for key in keys {
            object.shift_remove(*key);
        }
    }
    params
}

fn named(value: &Value) -> Option<(String, String)> {
    value
        .is_object()
        .then(|| (text(value, "name").into(), text(value, "digest").into()))
}

impl ConfigOperations {
    async fn target(&self, scope: &Value) -> Result<Target, ApiError> {
        Ok(match text(scope, "scope") {
            "project" => Target::Project(text(scope, "projectId").into()),
            "conversation" => {
                let id = text(scope, "conversationId");
                self.agents.target(id).await.map_err(failed)?
            }
            _ => Target::User,
        })
    }

    async fn document(&self, target: &Value) -> Result<DocumentTarget, ApiError> {
        if target.get("legacyFile").is_some_and(|file| !file.is_null()) {
            return Err(failed("Legacy files cannot be repaired"));
        }
        let scope = self.target(&target["scope"]).await?;
        Ok(match text(target, "document") {
            "profile" => DocumentTarget::Profile(scope, text(target, "name").into()),
            "conversation-defaults" => DocumentTarget::ConversationDefaults(scope),
            _ => DocumentTarget::Agent(scope),
        })
    }

    fn project(&self, id: &str) -> Result<Project, ApiError> {
        self.agents.files().project(id).map_err(failed)
    }

    fn notify(&self, event: &str, data: Value) {
        self.hub.publish(event, data);
    }

    async fn agent(&self, method: &str, params: Value) -> Reply {
        let agents = &self.agents;
        match method {
            "agentConfiguration.get" => {
                let scope = self.target(&params["scope"]).await?;
                agents.get_scope(&scope).await.map_err(failed)
            }
            "agentConfiguration.save" => {
                let scope = self.target(&params["scope"]).await?;
                let rules = params["changes"]["permissionRuleSetId"].as_str();
                if let (Target::Conversation { child: true, .. }, Some(rules)) = (&scope, rules) {
                    self.permissions.validate(rules).await.map_err(failed)?;
                }
                let mutation = without(params, &["scope"]);
                agents.save_scope(&scope, &mutation).await.map_err(failed)
            }
            "agentConfiguration.getEffective" => {
                let id = text(&params, "conversationId");
                agents.effective_view(id).await.map_err(failed)
            }
            "agentConfiguration.resolveProject" => {
                let profile = named(&params["agentProfile"]);
                let profile = profile.as_ref().map(|(n, d)| (n.as_str(), d.as_str()));
                let id = text(&params, "projectId");
                let resolved = self
                    .creation
                    .resolve_project(id, profile, &params["overrides"]);
                resolved.await.map_err(failed)
            }
            "agentConfiguration.reload" => {
                let target = self.document(&params["target"]).await?;
                let diagnostics = reload_target(agents, &target).await.map_err(failed)?;
                Ok(json!({"status": "reloaded", "diagnostics": diagnostics}))
            }
            "agentConfiguration.repairPreview" => {
                let target = self.document(&params["target"]).await?;
                let profile = named(&params["targetProfile"]);
                let preview = agents
                    .repair_preview(&target, &params["replacement"], profile.as_ref())
                    .await;
                match preview {
                    Ok(preview) => Ok(json!({"status": "ready", "preview": preview})),
                    Err(error) => agents.document_failure(&target, &error).map_err(failed),
                }
            }
            "agentConfiguration.repairApply" => {
                let target = self.document(&params["target"]).await?;
                let input = RepairApply {
                    target: target.clone(),
                    source_digest: text(&params, "sourceDigest").into(),
                    candidate_digest: text(&params, "candidateDigest").into(),
                    candidate_version: params["candidateVersion"].whole_u64().unwrap_or_default(),
                    candidate: params["candidate"].clone(),
                    target_profile: named(&params["targetProfile"]),
                };
                match agents.repair_apply(&input).await {
                    Ok(applied) => Ok(applied),
                    Err(error) => agents.document_failure(&target, &error).map_err(failed),
                }
            }
            "conversationDefaults.get" => {
                let scope = self.target(&params["scope"]).await?;
                agents.get_creation(&scope).await.map_err(failed)
            }
            "conversationDefaults.save" => {
                let scope = self.target(&params["scope"]).await?;
                let mutation = without(params, &["scope"]);
                let saved = agents.save_creation_scope(&scope, &mutation).await;
                saved.map_err(failed)
            }
            "agentProfiles.list" => {
                let scope = self.target(&params["scope"]).await?;
                let child = text(&params, "role") == "child";
                let listed = agents.profiles().list_for_editing(&scope, child).await;
                listed.map_err(failed)
            }
            "agentProfiles.read" => {
                let scope = self.target(&params["scope"]).await?;
                let child = text(&params, "role") == "child";
                let read = agents.read_profile(&scope, text(&params, "name"), child);
                read.await.map_err(failed)
            }
            "agentProfiles.save" => {
                let scope = self.target(&params["scope"]).await?;
                let saved = agents.save_profile(
                    &scope,
                    text(&params, "name"),
                    text(&params, "expectedDigest"),
                    params["definition"].clone(),
                );
                saved.await.map_err(failed)
            }
            "agentProfiles.delete" | "agentProfiles.reset" => {
                let scope = self.target(&params["scope"]).await?;
                let (name, digest) = (text(&params, "name"), text(&params, "expectedDigest"));
                let deleted = agents.delete_profile(&scope, name, digest).await;
                deleted.map_err(failed)
            }
            _ => Err(failed(format!("Unknown operation {method}"))),
        }
    }

    async fn permission(&self, method: &str, params: Value) -> Reply {
        let permissions = &self.permissions;
        if method == "permissionRuleSet.list" {
            return permissions.rule_set_list().await.map_err(failed);
        }
        if method == "permission.configuration.get" {
            let project = optional(&params, "projectId");
            return permissions.configuration(project).await.map_err(failed);
        }
        let target = RuleTarget {
            scope: text(&params, "scope").into(),
            project_id: optional(&params, "projectId").map(str::to_owned),
            rule_set_id: text(&params, "ruleSetId").into(),
        };
        let changed = if method == "permission.rule.save" {
            let previous = optional(&params, "previousRuleId").map(str::to_owned);
            let saved = permissions.save_rule(&target, previous, &params["rule"]);
            saved.await
        } else {
            let id = text(&params, "ruleId").to_owned();
            permissions.delete_rule(&target, id).await
        };
        // Also after a failed write: the file may have changed.
        self.effects.configuration_published();
        changed.map_err(failed)
    }

    async fn skill(&self, method: &str, params: Value) -> Reply {
        let files = self.agents.files();
        let (trust, home, user_home) = (
            files.trust.clone(),
            files.paths.home.clone(),
            files.paths.user_home.clone(),
        );
        let project = optional(&params, "projectId")
            .map(|id| self.project(id))
            .transpose()?;
        let sources = self.skills.clone();
        let name = optional(&params, "name").map(str::to_owned);
        let review = method == "skill.review";
        if !review {
            sources.ready().await;
        }
        let found = tokio::task::spawn_blocking(move || {
            let directory = project.as_ref().map(|p| p.directory.as_path());
            let roots = skill_roots_in(directory, &home, &user_home);
            let id = project.as_ref().map(|p| p.id.as_str());
            if review {
                let (id, name) = (id.unwrap_or_default(), name.unwrap_or_default());
                return project_skill_review(&roots, &trust, id, &name);
            }
            let agent_browser = sources.agent_browser.skills();
            let browser_valet = sources.browser_valet.skills();
            let catalogs = Catalogs {
                nerve: &sources.nerve,
                agent_browser: &agent_browser,
                browser_valet: &browser_valet,
            };
            let skills = available_skills(&roots, id.map(|id| (&trust, id)), catalogs)?;
            Ok(json!({ "skills": skills }))
        })
        .await;
        found.map_err(failed)?.map_err(failed)
    }

    async fn attention(&self, params: &Value) -> Reply {
        let project = optional(params, "projectId")
            .map(|id| self.project(id))
            .transpose()?;
        let mut found = Vec::new();
        for project_scope in [false, true] {
            let context = ResourceContext {
                project_scope,
                project_id: project.as_ref().map(|p| p.id.clone()),
                project_directory: project.as_ref().map(|p| p.directory.clone()),
                conversation_id: None,
            };
            if project_scope && project.is_none() {
                // The reference asks each provider for the project scope too; without a
                // project they have nothing to report.
                continue;
            }
            found.extend(self.resources.list(&context).await);
        }
        found.retain(needs_attention);
        Ok(json!({ "resources": found }))
    }

    async fn configuration(&self, method: &str, params: Value) -> Reply {
        if method == "configuration.attention" {
            return self.attention(&params).await;
        }
        let decide = method == "configuration.decide";
        let target = if decide { &params["target"] } else { &params };
        let target = ReviewTarget {
            kind: text(target, "kind").into(),
            project_id: (text(target, "scope") == "project")
                .then(|| text(target, "projectId").to_owned()),
            id: text(target, "id").into(),
        };
        if !decide {
            return self.review.review(&target).await.map_err(failed);
        }
        let trusted = params["trusted"].as_bool().unwrap_or_default();
        let decided = self
            .review
            .decide(&target, text(&params, "digest"), trusted)
            .await
            .map_err(failed)?;
        // Every window and device refreshes what shows the item.
        self.notify(
            "configuration.decided",
            json!({"target": decided["target"], "state": decided["state"]}),
        );
        Ok(decided)
    }

    async fn settings(&self, method: &str, params: Value) -> Reply {
        match method {
            "settings.get" => {
                let settings = self.settings.current().settings().map_err(failed)?;
                serde_json::to_value(settings).map_err(failed)
            }
            "settings.update" => {
                self.assert_editable(&params["application"])?;
                let settings = self.write_settings(&params).await?;
                Ok(json!({ "settings": settings }))
            }
            "applicationConfiguration.get" => {
                let snapshot = match self.application.active() {
                    Some(snapshot) => snapshot,
                    None => self.application.resolve(&self.settings).map_err(failed)?,
                };
                serde_json::to_value(snapshot).map_err(failed)
            }
            _ => {
                self.assert_editable(&params["application"])?;
                let patch = self.remote_access(params)?;
                self.write_settings(&patch).await?;
                let snapshot = self.application.resolve(&self.settings).map_err(failed)?;
                let snapshot = serde_json::to_value(snapshot).map_err(failed)?;
                self.notify(
                    "applicationConfiguration.updated",
                    json!({"snapshot": snapshot}),
                );
                Ok(snapshot)
            }
        }
    }

    /// `patch` is null when a change has no `application` part.
    fn assert_editable(&self, patch: &Value) -> Result<(), ApiError> {
        if patch.is_null() {
            return Ok(());
        }
        let snapshot = match self.application.active() {
            Some(snapshot) => snapshot,
            None => self.application.resolve(&self.settings).map_err(failed)?,
        };
        let patch: ApplicationSettingsPatch =
            serde_json::from_value(patch.clone()).map_err(failed)?;
        assert_application_editable(&snapshot, &patch, &config::check_peers).map_err(failed)
    }

    /// Turning remote access on or off moves a loopback or wildcard host with it.
    fn remote_access(&self, mut patch: Value) -> Result<Value, ApiError> {
        let network = &patch["application"]["network"];
        let Some(allow) = network["allowRemote"].as_bool() else {
            return Ok(patch);
        };
        if !network["host"].is_null() {
            return Ok(patch);
        }
        let settings = self.settings.current().settings().map_err(failed)?;
        let settings = serde_json::to_value(settings).map_err(failed)?;
        let host = settings["application"]["network"]["host"]
            .as_str()
            .unwrap_or_default();
        let next = match (allow, host) {
            (true, "127.0.0.1" | "localhost") => "0.0.0.0",
            (false, "0.0.0.0" | "::") => "127.0.0.1",
            (_, host) => host,
        };
        patch["application"]["network"]["host"] = next.into();
        Ok(patch)
    }

    /// Saves a settings patch and tells everyone who depends on it.
    async fn write_settings(&self, patch: &Value) -> Result<Value, ApiError> {
        let settings = self.settings.patch_settings(patch.clone()).await;
        let settings = serde_json::to_value(settings.map_err(failed)?).map_err(failed)?;
        self.effects.settings_changed();
        let network = &patch["application"]["network"];
        if network["remoteAccess"].is_object() || !network["httpsPort"].is_null() {
            self.effects.apply_remote_access();
        }
        self.notify("settings.updated", json!({ "settings": settings }));
        let changed = |key: &str| !patch[key].is_null();
        self.effects
            .reconcile_voice(changed("speech"), changed("transcription"))
            .await;
        Ok(settings)
    }

    async fn project_configuration(&self, method: &str, params: Value) -> Reply {
        let project = self.project(text(&params, "projectId"))?;
        let migrations = &self.agents.files().migrations;
        if method == "project.configuration.health" {
            return Ok(migrations.health(&project.id));
        }
        let confirmed = params["confirm"].as_bool().unwrap_or_default();
        let resolved = migrations.resolve(
            &project,
            text(&params, "type"),
            text(&params, "action"),
            confirmed,
        );
        let health = resolved.await.map_err(failed)?;
        self.effects.configuration_published();
        Ok(health)
    }

    fn call(self: Arc<Self>, method: &'static str, params: Value) -> BoxFuture<'static, Reply> {
        async move {
            // Projects and working directories are answered from memory.
            self.facts.refresh().await.map_err(failed)?;
            match method.split('.').next().unwrap_or_default() {
                "settings" | "applicationConfiguration" => self.settings(method, params).await,
                "permission" | "permissionRuleSet" => self.permission(method, params).await,
                "skill" => self.skill(method, params).await,
                "configuration" => self.configuration(method, params).await,
                "project" => self.project_configuration(method, params).await,
                _ => self.agent(method, params).await,
            }
        }
        .boxed()
    }
}

/// Makes a review decision take effect before the decision replies.
struct Decided {
    agents: AgentService,
    permissions: PermissionSource,
    engine: Engine,
    effects: Arc<Effects>,
}

#[async_trait]
impl nerve_config::review::Decided for Decided {
    async fn decided(
        &self,
        target: &ReviewTarget,
        path: Option<&std::path::Path>,
    ) -> nerve_config::Result<()> {
        self.effects.configuration_published();
        let scope = match &target.project_id {
            Some(id) => Target::Project(id.clone()),
            None => Target::User,
        };
        match target.kind.as_str() {
            "agent-preferences" => {
                self.agents.invalidate_resources();
                self.agents.reload(&scope, false, None).await?;
            }
            "agent-profile" => {
                self.agents.invalidate_resources();
                self.agents.profiles().reload(&scope, &target.id).await?;
            }
            "rule-set" | "permission-overlay" => {
                if let Some(path) = path {
                    let paths = [path.to_path_buf()];
                    self.permissions.reload(Some(&paths)).await;
                }
            }
            // Skills and suggestions are read when used; extensions reload in their
            // own consent path.
            _ => {}
        }
        let failed = |error: nerve_core::Error| nerve_config::ConfigError::msg(error.to_string());
        let engine = &self.engine;
        engine
            .retry_configuration_blocked(None)
            .await
            .map_err(failed)?;
        engine.reconcile_plan_reviews(None).await.map_err(failed)
    }
}

/// What the operations are built from.
pub struct Dependencies<'a> {
    pub home: std::path::PathBuf,
    pub configuration: Arc<AgentConfiguration>,
    pub permissions: PermissionSource,
    pub settings: HomeSettings,
    pub engine: Engine,
    pub hub: Arc<Hub>,
    pub effects: Arc<Effects>,
    pub extensions: &'a Extensions,
    pub tools: Arc<Catalog>,
    pub models: Catalogue,
    pub providers: Arc<ProviderSettings>,
    /// The project's launch catalog, asked after the preferences.
    pub launch_resources: Box<dyn ResourceProvider>,
    /// The providers of other areas, asked after these.
    pub more_resources: Vec<Box<dyn ResourceProvider>>,
    /// The reviewed kinds of other areas.
    pub more_reviews: Vec<Arc<dyn ReviewSource>>,
}

/// Connects the causes of configuration changes to their effects and notices, then
/// registers the operations.
pub fn start(
    registry: &mut dyn OperationRegistry,
    dependencies: Dependencies<'_>,
) -> Result<(), RegisterError> {
    let Dependencies {
        home,
        configuration,
        permissions,
        settings,
        engine,
        hub,
        effects,
        extensions,
        tools,
        models,
        providers,
        launch_resources,
        more_resources,
        more_reviews,
    } = dependencies;
    let agents = configuration.agents.clone();
    effects.bind_configuration(agents.clone(), permissions.clone());
    watch(&agents, &hub, &effects);

    let files = agents.files();
    for kind in nerve_config::project::types::builtin() {
        files.migrations.register(kind);
    }
    let health = hub.clone();
    files.migrations.on_health_changed(move |_, changed| {
        health.publish("project.configuration.health", changed);
    });

    let decided = Arc::new(Decided {
        agents: agents.clone(),
        permissions: permissions.clone(),
        engine: engine.clone(),
        effects: effects.clone(),
    });
    let mut reviews = extensions.couple(&agents, &hub, &effects);
    reviews.extend(more_reviews);
    let review = ReviewService::new(agents.clone(), permissions.engine(), decided, reviews);

    // Order matters for reload: rule sets before the preferences that select them.
    let skills = configuration.skills.clone();
    let shipped = skills.clone();
    let mut resources = ResourceRegistry::default();
    resources.register(Box::new(PermissionResources(permissions.clone())));
    resources.register(Box::new(AgentResources {
        service: agents.clone(),
        permissions: permissions.clone(),
    }));
    resources.register(launch_resources);
    resources.register(extensions.mcp_resources());
    resources.register(Box::new(SkillResources {
        home: files.paths.home.clone(),
        user_home: files.paths.user_home.clone(),
        builtin: Arc::new(move || {
            let shipped = shipped.clone();
            Box::pin(async move {
                shipped.ready().await;
                let mut all = shipped.nerve.as_ref().clone();
                all.extend(shipped.agent_browser.skills());
                all.extend(shipped.browser_valet.skills());
                all
            })
        }),
        trust: files.trust.clone(),
    }));
    resources.register(extensions.extension_resources());
    for provider in more_resources {
        resources.register(provider);
    }

    let resources = Arc::new(resources);
    let view = Arc::new(ConfigurationView {
        home: home.clone(),
        agents: agents.clone(),
        permissions: permissions.clone(),
        facts: configuration.facts.clone(),
        tools,
        models,
        providers,
        resources: resources.clone(),
    });
    extensions.bind_run_ports(Arc::new(move |call, _, ports| {
        let namespace = ConversationConfiguration::new(view.clone(), call);
        ports.configuration = Some(Arc::new(namespace));
    }));

    let operations = Arc::new(ConfigOperations {
        creation: Arc::new(configuration.creation.clone()),
        agents,
        permissions,
        facts: configuration.facts.clone(),
        settings,
        application: Application::new(&home),
        review,
        resources,
        skills,
        hub,
        effects,
    });
    // What this run uses; later saves only change what the next start will.
    if let Err(error) = operations.application.resolve(&operations.settings) {
        tracing::warn!(%error, "the application configuration cannot be resolved");
    }
    register(registry, &operations)
}

/// The notice of a changed document. Internal identities carry more; notices carry only
/// the scope.
fn notice(domain: Domain, target: &Target) -> (&'static str, Value) {
    let scoped = json!({ "scope": target.to_json() });
    match domain {
        Domain::Agent => ("agentConfiguration.changed", scoped),
        Domain::ConversationDefaults => ("conversationDefaults.changed", scoped),
        Domain::Profiles => {
            let data = match target {
                Target::Project(id) => json!({ "projectId": id }),
                _ => json!({}),
            };
            ("agentProfiles.changed", data)
        }
    }
}

/// Tells the services, then the clients, about every change of a scoped document.
fn watch(agents: &AgentService, hub: &Arc<Hub>, effects: &Arc<Effects>) {
    hub.attach_agents(agents.clone());
    let (hub, effects) = (hub.clone(), Arc::downgrade(effects));
    agents.subscribe(Arc::new(move |event| {
        let (domain, target) = match event {
            ServiceEvent::Changed(domain, target) => (domain, target),
            ServiceEvent::CreationActivated => {
                if let Some(effects) = effects.upgrade() {
                    effects.admission_invalidated();
                }
                return;
            }
            ServiceEvent::Summary(id) => {
                if let Some(effects) = effects.upgrade() {
                    effects.agent_summary_changed(id);
                }
                return;
            }
        };
        if let Some(effects) = effects.upgrade() {
            if *domain == Domain::Agent {
                let conversation = match target {
                    Target::Conversation { id, .. } => Some(id.as_str()),
                    _ => None,
                };
                effects.agent_configuration_changed(conversation);
            } else {
                effects.admission_invalidated();
            }
        }
        let (event, data) = notice(*domain, target);
        hub.publish(event, data);
        // A profile read or written can change what a scope resolves to.
        if *domain == Domain::Profiles {
            let (event, data) = notice(Domain::Agent, target);
            hub.publish(event, data);
        }
    }));
}

fn add<O>(
    registry: &mut dyn OperationRegistry,
    operations: &Arc<ConfigOperations>,
) -> Result<(), RegisterError>
where
    O: Operation,
    O::Params: nerve_contracts::Contract,
{
    let operations = operations.clone();
    registry.add(
        O::METHOD,
        Arc::new(move |_, params| {
            let params = read_params::<O>(params)?;
            Ok(operations.clone().call(O::METHOD, params))
        }),
    )
}

fn register(
    registry: &mut dyn OperationRegistry,
    operations: &Arc<ConfigOperations>,
) -> Result<(), RegisterError> {
    macro_rules! add {
        ($($operation:ty),+) => {
            $(add::<$operation>(registry, operations)?;)+
        };
    }
    add!(
        AgentConfigurationGet,
        AgentConfigurationSave,
        AgentConfigurationGetEffective,
        AgentConfigurationResolveProject,
        AgentConfigurationReload,
        AgentConfigurationRepairPreview,
        AgentConfigurationRepairApply,
        ConversationDefaultsGet,
        ConversationDefaultsSave,
        AgentProfilesList,
        AgentProfilesRead,
        AgentProfilesSave,
        AgentProfilesDelete,
        AgentProfilesReset,
        PermissionRuleSetList,
        PermissionConfigurationGet,
        PermissionRuleSave,
        PermissionRuleDelete,
        SkillList,
        SkillReview,
        ConfigurationAttention,
        ConfigurationReview,
        ConfigurationDecide,
        SettingsGet,
        SettingsUpdate,
        ApplicationConfigurationGet,
        ApplicationConfigurationUpdate,
        ProjectConfigurationHealth,
        ProjectConfigurationResolve
    );
    Ok(())
}

#[cfg(test)]
#[path = "tests/configuration.rs"]
mod tests;
