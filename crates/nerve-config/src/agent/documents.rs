//! Scopes, documents and diagnostics of the agent configuration. Port of
//! `document-adapters.ts` and `project-chains/store-ports.ts`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use nerve_contracts::{
    AgentPreferences, ChildConversationAgent, ConversationDefaults, LeadConversationAgent,
    ProfileDefinition, TrustedResourceKind,
};
use serde_json::{Map, Value, json};

use crate::error::{ConfigError, Result};
use crate::paths::{ConfigPaths, project_config_dir};
use crate::ports::ProjectLookup;
use crate::project::{
    Classification, Mutation, Project, ProjectMigration, ProjectType, link_free_path, types,
};
use crate::schema;
use crate::store::{Candidate, DocumentIssue, Documents, Health, Loaded, TrustCommit, issues_of};
use crate::trust::TrustStore;

/// Whose agent document.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Target {
    User,
    Project(String),
    Conversation {
        id: String,
        project_id: String,
        child: bool,
    },
}

impl Target {
    pub fn name(&self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Project(_) => "project",
            Self::Conversation { .. } => "conversation",
        }
    }

    pub fn id(&self) -> Option<&str> {
        match self {
            Self::User => None,
            Self::Project(id) => Some(id),
            Self::Conversation { id, .. } => Some(id),
        }
    }

    /// The preference scope a document belongs to: a conversation's is its project.
    pub fn preference(&self) -> Target {
        match self {
            Self::Conversation { project_id, .. } => Self::Project(project_id.clone()),
            other => other.clone(),
        }
    }

    /// The public `AgentScope` shape.
    pub fn to_json(&self) -> Value {
        match self {
            Self::User => json!({"scope": "user"}),
            Self::Project(id) => json!({"scope": "project", "projectId": id}),
            Self::Conversation { id, .. } => {
                json!({"scope": "conversation", "conversationId": id})
            }
        }
    }
}

/// One configuration document of a scope.
#[derive(Debug, Clone, PartialEq)]
pub enum DocumentTarget {
    Agent(Target),
    ConversationDefaults(Target),
    Profile(Target, String),
}

impl DocumentTarget {
    pub fn scope(&self) -> &Target {
        match self {
            Self::Agent(scope) | Self::ConversationDefaults(scope) | Self::Profile(scope, _) => {
                scope
            }
        }
    }

    /// The `ScopedConfigurationTarget` wire shape.
    pub fn to_json(&self) -> Value {
        let scope = match self.scope() {
            Target::User => serde_json::json!({"scope": "user"}),
            Target::Project(id) => serde_json::json!({"scope": "project", "projectId": id}),
            Target::Conversation { id, .. } => {
                serde_json::json!({"scope": "conversation", "conversationId": id})
            }
        };
        match self {
            Self::Agent(_) => serde_json::json!({"document": "agent", "scope": scope}),
            Self::ConversationDefaults(_) => {
                serde_json::json!({"document": "conversation-defaults", "scope": scope})
            }
            Self::Profile(_, name) => {
                serde_json::json!({"document": "profile", "scope": scope, "name": name})
            }
        }
    }
}

/// A `ConfigurationDiagnostic`.
pub fn diagnostic(
    target: &Target,
    document: &str,
    path: &str,
    code: &str,
    pointer: &str,
    schema_version: Option<f64>,
) -> Value {
    let mut out = Map::new();
    out.insert("scope".into(), target.name().into());
    if let Some(id) = target.id() {
        out.insert("scopeId".into(), id.into());
    }
    out.insert("document".into(), document.into());
    out.insert("path".into(), path.into());
    out.insert("code".into(), code.into());
    out.insert("pointer".into(), pointer.into());
    if let Some(version) = schema_version.filter(|v| v.fract() == 0.0) {
        out.insert("schemaVersion".into(), (version as i64).into());
    }
    let capability = if document == "conversation-defaults" {
        "conversation-creation"
    } else if document.starts_with("profile:") {
        "profile-selection"
    } else {
        "agent-execution"
    };
    out.insert("affectedCapability".into(), capability.into());
    let choices: &[&str] = match code {
        "future-version" => &["upgrade", "reload"],
        "io-error" => &["retry", "reload"],
        _ => &["reload", "repair", "reset"],
    };
    out.insert("recoveryChoices".into(), json!(choices));
    Value::Object(out)
}

pub fn issue_diagnostics(
    target: &Target,
    document: &str,
    path: &Path,
    issues: &[DocumentIssue],
    schema_version: Option<f64>,
) -> Vec<Value> {
    let path = path.to_string_lossy();
    issues
        .iter()
        .map(|issue| {
            let mut found = diagnostic(
                target,
                document,
                &path,
                &issue.code,
                &issue.pointer,
                schema_version,
            );
            if let Some(message) = &issue.message {
                found["message"] = message.clone().into();
            }
            found
        })
        .collect()
}

pub fn health_diagnostics(target: &Target, document: &str, health: &Health) -> Vec<Value> {
    match health {
        Health::Unavailable {
            path,
            issues,
            schema_version,
            ..
        } => issue_diagnostics(target, document, path, issues, *schema_version),
        _ => Vec::new(),
    }
}

/// Legacy profile receipts are readable metadata, never part of a new generation.
pub fn without_transition(document: &Value) -> Value {
    let mut document = document.clone();
    if let Some(object) = document.as_object_mut() {
        object.shift_remove("lastTransition");
    }
    document
}

fn parsed<T>(input: &Value) -> std::result::Result<Value, Vec<DocumentIssue>>
where
    T: nerve_contracts::Contract + serde::de::DeserializeOwned,
{
    schema::normalize::<T>(input).map_err(|issues| issues_of(&issues))
}

fn empty_document() -> Value {
    json!({"schemaVersion": 1, "revision": 0, "overrides": {}})
}

/// What the stores need to reach project files and trust.
#[derive(Clone)]
pub struct Files {
    pub paths: ConfigPaths,
    pub projects: Arc<dyn ProjectLookup>,
    pub migrations: ProjectMigration,
    pub trust: TrustStore,
}

impl Files {
    pub fn project(&self, id: &str) -> Result<Project> {
        let project = self
            .projects
            .project(id)
            .ok_or_else(|| ConfigError::msg(format!("Project not found: {id}")))?;
        Ok(Project {
            id: project.id,
            directory: PathBuf::from(project.directory),
        })
    }

    pub fn project_config(&self, id: &str, name: &str) -> Result<PathBuf> {
        Ok(project_config_dir(&self.project(id)?.directory).join(name))
    }

    /// Upgrades a project file before the store reads it. Issues block the scope unless the
    /// store can report them better from the file itself.
    pub(crate) async fn prepare(
        &self,
        project_id: &str,
        kind: Arc<dyn ProjectType>,
    ) -> Vec<DocumentIssue> {
        let Ok(project) = self.project(project_id) else {
            return vec![DocumentIssue::new("io-error", "")];
        };
        self.migrations.register(kind.clone());
        let loaded = self.migrations.load(&project, kind.as_ref()).await;
        let unavailable = |code: &str, pointer: String| {
            let message = format!(
                "{} are unavailable; {}",
                kind.label(),
                kind.reset_description()
            );
            vec![DocumentIssue {
                message: Some(message),
                ..DocumentIssue::new(code, pointer)
            }]
        };
        // Anywhere else, the file the store reads is not the one that was loaded.
        let in_place = link_free_path(&project.directory, Path::new(kind.path()))
            .await
            .is_ok_and(|path| path == loaded.path);
        match loaded.classification {
            Classification::Corrupted if loaded.source_digest.is_some() && in_place => Vec::new(),
            Classification::Corrupted => unavailable("invalid-value", String::new()),
            Classification::Incompatible => {
                unavailable("future-version", format!("/{}", kind.version().0))
            }
            _ => Vec::new(),
        }
    }

    /// Writes a project document through the upgrade engine.
    pub(crate) async fn persist(
        &self,
        project_id: &str,
        kind: Arc<dyn ProjectType>,
        mut candidate: Candidate<'_>,
    ) -> Result<String> {
        let project = self.project(project_id)?;
        self.migrations.register(kind.clone());
        let writer = kind.clone();
        self.migrations
            .transact(
                &project,
                kind.as_ref(),
                move |_| {
                    Box::pin(async move {
                        let document = candidate.prepare().await?;
                        let value = writer
                            .validate(&document)
                            .map_err(|error| ConfigError::msg(error.0))?;
                        let text = writer.encode(&value)?;
                        Ok((text, Mutation::Write(value)))
                    })
                },
                true,
            )
            .await
    }

    fn capture_user(
        &self,
        kind: TrustedResourceKind,
        path: &Path,
        source: Option<Vec<u8>>,
    ) -> Result<Option<TrustCommit>> {
        Ok(self
            .trust
            .capture(kind, None, path, source.as_deref())?
            .map(|commit| commit.into_store_commit()))
    }
}

/// Version fields project files carry and documents do not.
fn strip_version(input: Value) -> Value {
    match input {
        Value::Object(mut object) => {
            object.shift_remove("version");
            Value::Object(object)
        }
        other => other,
    }
}

fn add_version(mut document: Value, version: u64) -> Value {
    document["version"] = version.into();
    document
}

/// Decides whether a conversation document may still be activated.
pub type PublicationGuard = Arc<dyn Fn(&str) -> bool + Send + Sync>;
pub type Changed = Arc<dyn Fn(&Target) + Send + Sync>;

/// `agent.json` of every scope.
pub struct AgentDocuments {
    pub files: Files,
    pub guard: PublicationGuard,
    pub changed: Changed,
}

#[async_trait]
impl Documents for AgentDocuments {
    type Scope = Target;

    fn path(&self, target: &Target) -> Result<PathBuf> {
        Ok(match target {
            Target::User => self.files.paths.user_config_dir().join("agent.json"),
            Target::Project(id) => self.files.project_config(id, "agent.json")?,
            Target::Conversation { id, .. } => self
                .files
                .paths
                .conversation_config_dir(id)?
                .join("agent.json"),
        })
    }

    fn required(&self, target: &Target) -> bool {
        matches!(target, Target::Conversation { .. })
    }

    fn empty(&self, _: &Target) -> Value {
        empty_document()
    }

    fn parse(
        &self,
        input: &Value,
        target: &Target,
    ) -> std::result::Result<Value, Vec<DocumentIssue>> {
        match target {
            Target::Conversation { child: true, .. } => parsed::<ChildConversationAgent>(input),
            Target::Conversation { .. } => parsed::<LeadConversationAgent>(input),
            _ => parsed::<AgentPreferences>(input),
        }
    }

    fn supported_version(&self) -> u64 {
        1
    }

    async fn before_load(&self, target: &Target) -> Vec<DocumentIssue> {
        let Target::Project(id) = target else {
            return Vec::new();
        };
        let issues = self.files.prepare(id, types::agent_settings()).await;
        // The capability file is loaded with the agent settings; no chain depends on it.
        self.files.prepare(id, types::capabilities()).await;
        issues
    }

    fn read_disk(&self, input: Value, target: &Target) -> Value {
        match target {
            Target::Project(_) => strip_version(input),
            _ => input,
        }
    }

    fn to_disk(&self, document: Value, target: &Target) -> Value {
        match target {
            Target::Project(_) => add_version(document, 2),
            _ => document,
        }
    }

    async fn persist(&self, target: &Target, candidate: Candidate<'_>) -> Option<Result<String>> {
        let Target::Project(id) = target else {
            return None;
        };
        Some(
            self.files
                .persist(id, types::agent_settings(), candidate)
                .await,
        )
    }

    async fn capture_trust(
        &self,
        target: &Target,
        path: &Path,
        source: Option<Vec<u8>>,
    ) -> Result<Option<TrustCommit>> {
        match target {
            Target::User => {
                self.files
                    .capture_user(TrustedResourceKind::Capabilities, path, source)
            }
            _ => Ok(None),
        }
    }

    fn publish(&self, target: &Target, _: &Loaded) -> Result<()> {
        if let Target::Conversation { id, .. } = target
            && !(self.guard)(id)
        {
            return Err(ConfigError::msg(
                "Conversation dependencies changed before publication",
            ));
        }
        Ok(())
    }

    fn published(&self, target: &Target) {
        (self.changed)(target);
    }
}

/// `conversation-defaults.json` of the user and projects.
pub struct CreationDocuments {
    pub files: Files,
    pub changed: Changed,
}

#[async_trait]
impl Documents for CreationDocuments {
    type Scope = Target;

    fn path(&self, target: &Target) -> Result<PathBuf> {
        let name = "conversation-defaults.json";
        Ok(match target.preference() {
            Target::Project(id) => self.files.project_config(&id, name)?,
            _ => self.files.paths.user_config_dir().join(name),
        })
    }

    fn required(&self, _: &Target) -> bool {
        false
    }

    fn empty(&self, _: &Target) -> Value {
        empty_document()
    }

    fn parse(&self, input: &Value, _: &Target) -> std::result::Result<Value, Vec<DocumentIssue>> {
        parsed::<ConversationDefaults>(input)
    }

    fn supported_version(&self) -> u64 {
        1
    }

    async fn before_load(&self, target: &Target) -> Vec<DocumentIssue> {
        match target {
            Target::Project(id) => self.files.prepare(id, types::conversation_defaults()).await,
            _ => Vec::new(),
        }
    }

    async fn persist(&self, target: &Target, candidate: Candidate<'_>) -> Option<Result<String>> {
        let Target::Project(id) = target else {
            return None;
        };
        Some(
            self.files
                .persist(id, types::conversation_defaults(), candidate)
                .await,
        )
    }

    fn published(&self, target: &Target) {
        (self.changed)(target);
    }
}

/// One profile file.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProfileTarget {
    /// `User` or `Project`.
    pub scope: Target,
    pub name: String,
}

pub fn is_profile_name(name: &str) -> bool {
    types::profile(name).is_ok()
}

pub struct ProfileDocuments {
    pub files: Files,
    pub changed: Changed,
    pub published: Changed,
}

impl ProfileDocuments {
    pub fn directory(&self, scope: &Target) -> Result<PathBuf> {
        Ok(match scope {
            Target::Project(id) => {
                let project = self.files.project(id)?;
                self.files.paths.profile_dir(Some(&project.directory))
            }
            _ => self.files.paths.profile_dir(None),
        })
    }
}

#[async_trait]
impl Documents for ProfileDocuments {
    type Scope = ProfileTarget;

    fn path(&self, target: &ProfileTarget) -> Result<PathBuf> {
        if !is_profile_name(&target.name) {
            return Err(ConfigError::msg(format!(
                "Invalid profile name: {}",
                target.name
            )));
        }
        Ok(self
            .directory(&target.scope)?
            .join(format!("{}.json", target.name)))
    }

    fn required(&self, _: &ProfileTarget) -> bool {
        true
    }

    fn empty(&self, _: &ProfileTarget) -> Value {
        Value::Null
    }

    fn parse(
        &self,
        input: &Value,
        target: &ProfileTarget,
    ) -> std::result::Result<Value, Vec<DocumentIssue>> {
        let profile = parsed::<ProfileDefinition>(input)?;
        if profile["name"] != target.name.as_str() {
            return Err(vec![DocumentIssue::new("invalid-value", "")]);
        }
        Ok(profile)
    }

    fn supported_version(&self) -> u64 {
        1
    }

    fn revisioned(&self) -> bool {
        false
    }

    async fn before_load(&self, target: &ProfileTarget) -> Vec<DocumentIssue> {
        match (&target.scope, types::profile(&target.name)) {
            (Target::Project(id), Ok(kind)) => self.files.prepare(id, kind).await,
            _ => Vec::new(),
        }
    }

    fn read_disk(&self, input: Value, target: &ProfileTarget) -> Value {
        match target.scope {
            Target::Project(_) => strip_version(input),
            _ => input,
        }
    }

    fn to_disk(&self, document: Value, target: &ProfileTarget) -> Value {
        match target.scope {
            Target::Project(_) => add_version(document, 3),
            _ => document,
        }
    }

    async fn persist(
        &self,
        target: &ProfileTarget,
        candidate: Candidate<'_>,
    ) -> Option<Result<String>> {
        let Target::Project(id) = &target.scope else {
            return None;
        };
        let kind = match types::profile(&target.name) {
            Ok(kind) => kind,
            Err(error) => return Some(Err(ConfigError::msg(error.0))),
        };
        Some(self.files.persist(id, kind, candidate).await)
    }

    async fn capture_trust(
        &self,
        target: &ProfileTarget,
        path: &Path,
        source: Option<Vec<u8>>,
    ) -> Result<Option<TrustCommit>> {
        match target.scope {
            Target::User => {
                self.files
                    .capture_user(TrustedResourceKind::AgentProfile, path, source)
            }
            _ => Ok(None),
        }
    }

    fn changed(&self, target: &ProfileTarget) {
        (self.changed)(&target.scope);
    }

    fn published(&self, target: &ProfileTarget) {
        (self.published)(&target.scope);
    }
}
