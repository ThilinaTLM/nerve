//! Extension settings at user, project and conversation scope: revisioned `extensions.json`
//! documents. The project file is used only when its exact content is trusted. Port of
//! `extension-settings-service.ts`.

use nerve_compat::json::WholeNumber as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

use async_trait::async_trait;
use futures::future::BoxFuture;
use indexmap::IndexMap;
use nerve_contracts::{ExtensionEntry, ExtensionsDocument, TrustState, TrustedResourceKind};
use serde_json::{Map, Value, json};

use super::{
    Definition, EntryUpgrade, Layer, LayerName, Resolution, SettingIssue, SettingsDiagnostic,
    field_allows_scope, resolve_extensions, schema_fields, upgrade_entry, validate_settings,
};
use crate::agent::documents::{Files, Target};
use crate::error::{ConfigError, Result};
use crate::fence::Counter;
use crate::ports::ExtensionCatalog;
use crate::project::types;
use crate::schema;
use crate::store::{
    Candidate, DocumentIssue, Documents, Expected, Health, Loaded, MISSING, Saved, ScopedStore,
    issues_of,
};
use crate::trust::to_trusted_digest;

type Entries = IndexMap<String, ExtensionEntry>;
pub type Listener = Arc<dyn Fn(&Target) + Send + Sync>;

#[derive(Default)]
struct Signals {
    /// Raised by user and project changes. A conversation's own file is written while it is
    /// created, so it must not invalidate that creation.
    epoch: Counter,
    listeners: RwLock<Vec<Listener>>,
}

pub struct ExtensionDocuments {
    files: Files,
    signals: Arc<Signals>,
}

#[async_trait]
impl Documents for ExtensionDocuments {
    type Scope = Target;

    fn path(&self, target: &Target) -> Result<PathBuf> {
        let name = "extensions.json";
        Ok(match target {
            Target::User => self.files.paths.user_config_dir().join(name),
            Target::Project(id) => self.files.project_config(id, name)?,
            Target::Conversation { id, .. } => {
                self.files.paths.conversation_config_dir(id)?.join(name)
            }
        })
    }

    fn required(&self, _: &Target) -> bool {
        false
    }

    fn empty(&self, _: &Target) -> Value {
        json!({"schemaVersion": 1, "revision": 0, "extensions": {}})
    }

    fn parse(&self, input: &Value, _: &Target) -> std::result::Result<Value, Vec<DocumentIssue>> {
        schema::normalize::<ExtensionsDocument>(input).map_err(|issues| issues_of(&issues))
    }

    fn supported_version(&self) -> u64 {
        1
    }

    async fn before_load(&self, target: &Target) -> Vec<DocumentIssue> {
        match target {
            Target::Project(id) => self.files.prepare(id, types::extensions()).await,
            _ => Vec::new(),
        }
    }

    async fn persist(&self, target: &Target, candidate: Candidate<'_>) -> Option<Result<String>> {
        let Target::Project(id) = target else {
            return None;
        };
        Some(self.files.persist(id, types::extensions(), candidate).await)
    }

    fn publish(&self, target: &Target, loaded: &Loaded) -> Result<()> {
        // A scope's first load only reads what was on disk; resolving triggers it.
        if loaded.generation <= 1 {
            return Ok(());
        }
        if !matches!(target, Target::Conversation { .. }) {
            self.signals.epoch.bump();
        }
        let listeners = self
            .signals
            .listeners
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        for listener in listeners {
            listener(target);
        }
        Ok(())
    }
}

/// One scope as a client sees it.
#[derive(Debug, Clone)]
pub struct ScopeRead {
    pub target: Target,
    /// `ready`, `missing` or `unavailable`.
    pub status: &'static str,
    pub path: String,
    pub revision: u64,
    pub digest: String,
    pub entries: Entries,
    /// Only for a project.
    pub trust_state: Option<TrustState>,
    pub issues: Vec<DocumentIssue>,
}

/// Whose settings are resolved.
#[derive(Debug, Clone, Default)]
pub struct Context {
    pub child: bool,
    pub project_id: Option<String>,
    pub conversation_id: Option<String>,
    /// The `appliedProfile` of the conversation.
    pub applied_profile: Option<Value>,
}

/// How far down a resolution reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpTo {
    User,
    Project,
    Conversation,
}

/// Replaces the stored entry: omitted keys are removed.
#[derive(Debug, Clone, Default)]
pub struct SaveEntry {
    pub id: String,
    pub enabled: Option<bool>,
    pub settings: Option<Map<String, Value>>,
    /// Fields a profile requirement locks.
    pub locked: Vec<String>,
}

#[derive(Debug, Clone)]
pub enum SaveOutcome {
    Saved(Saved),
    Conflict,
    Unavailable,
    ReadOnly(String),
    Invalid(Vec<SettingIssue>),
}

struct ProfileEntries {
    name: String,
    recommendations: Option<Entries>,
    requirements: Option<Entries>,
}

fn profile_entries(applied: Option<&Value>) -> ProfileEntries {
    let entries = |key: &str| {
        let value = &applied?["extensions"][key];
        serde_json::from_value::<Entries>(value.clone()).ok()
    };
    ProfileEntries {
        name: applied
            .and_then(|a| a["name"].as_str())
            .unwrap_or_default()
            .to_owned(),
        recommendations: entries("recommendations"),
        requirements: entries("requirements"),
    }
}

struct Inner {
    files: Files,
    store: ScopedStore<ExtensionDocuments>,
    catalog: Arc<dyn ExtensionCatalog>,
    signals: Arc<Signals>,
}

#[derive(Clone)]
pub struct ExtensionSettings {
    inner: Arc<Inner>,
}

impl ExtensionSettings {
    pub fn new(files: Files, catalog: Arc<dyn ExtensionCatalog>) -> Self {
        let signals: Arc<Signals> = Arc::default();
        let store = ScopedStore::new(ExtensionDocuments {
            files: files.clone(),
            signals: signals.clone(),
        });
        Self {
            inner: Arc::new(Inner {
                files,
                store,
                catalog,
                signals,
            }),
        }
    }

    pub fn epoch(&self) -> &Counter {
        &self.inner.signals.epoch
    }

    pub fn subscribe(&self, listener: Listener) {
        self.inner
            .signals
            .listeners
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .push(listener);
    }

    /// Definitions differ by project: installed extensions do.
    pub fn definitions(&self, project_id: Option<&str>) -> Vec<Definition> {
        let directory = project_id
            .and_then(|id| self.inner.files.project(id).ok())
            .map(|project| project.directory);
        self.inner
            .catalog
            .definitions(directory.as_deref().map(Path::new))
    }

    fn describe(&self, target: &Target, health: &Health) -> ScopeRead {
        let empty = |status, path: &Path, digest: String, issues| ScopeRead {
            target: target.clone(),
            status,
            path: path.to_string_lossy().into_owned(),
            revision: 0,
            digest,
            entries: Entries::new(),
            trust_state: None,
            issues,
        };
        let (loaded, status) = match health {
            Health::Unavailable {
                path,
                issues,
                source_digest,
                ..
            } => {
                let digest = source_digest.clone().unwrap_or_else(|| MISSING.to_owned());
                return empty("unavailable", path, digest, issues.clone());
            }
            Health::Ready(loaded) => (loaded, "ready"),
            Health::MissingOptional(loaded) => (loaded, "missing"),
        };
        let mut read = empty(status, &loaded.path, loaded.digest.clone(), Vec::new());
        read.revision = loaded.revision;
        read.entries =
            serde_json::from_value(loaded.document["extensions"].clone()).unwrap_or_default();
        if let Target::Project(id) = target {
            read.trust_state = Some(if loaded.digest == MISSING {
                TrustState::Trusted
            } else {
                self.inner.files.trust.state(
                    TrustedResourceKind::Capabilities,
                    Some(id),
                    &read.path,
                    &to_trusted_digest(&loaded.digest),
                )
            });
        }
        read
    }

    pub async fn read(&self, target: &Target) -> Result<ScopeRead> {
        let health = self.inner.store.ensure_loaded(target).await?;
        Ok(self.describe(target, &health))
    }

    pub async fn reload(&self, target: &Target) -> Result<ScopeRead> {
        let health = self.inner.store.reload(target).await?;
        Ok(self.describe(target, &health))
    }

    /// Layers lowest first, plus what could not be used. A child uses only its own file.
    async fn layers(
        &self,
        context: &Context,
        up_to: UpTo,
    ) -> Result<(
        Vec<(LayerName, Option<String>, bool, Entries)>,
        Vec<SettingsDiagnostic>,
    )> {
        let mut layers = Vec::new();
        let mut diagnostics = Vec::new();
        let mut take =
            |layer: LayerName,
             read: ScopeRead,
             layers: &mut Vec<(LayerName, Option<String>, bool, Entries)>| {
                let skipped = if read.status == "unavailable" {
                    let codes: Vec<&str> = read.issues.iter().map(|i| i.code.as_str()).collect();
                    let codes = if codes.is_empty() {
                        "unreadable".to_owned()
                    } else {
                        codes.join(", ")
                    };
                    Some((
                        "file-unavailable",
                        format!(
                            "The {} extension settings file is unavailable ({codes}); defaults apply.",
                            layer.as_str()
                        ),
                    ))
                } else {
                    match read.trust_state {
                    Some(TrustState::Declined) => Some((
                        "project-declined",
                        "The user declined the project's extension settings, so they are ignored."
                            .to_owned(),
                    )),
                    Some(TrustState::NeedsReview) => Some((
                        "project-needs-review",
                        "The project's extension settings wait for the user's review and are ignored until then."
                            .to_owned(),
                    )),
                    _ => None,
                }
                };
                match skipped {
                    Some((code, message)) => diagnostics.push(SettingsDiagnostic {
                        error: code == "file-unavailable",
                        code,
                        extension_id: None,
                        layer,
                        field: None,
                        message,
                    }),
                    None => layers.push((layer, None, false, read.entries)),
                }
            };
        if !context.child {
            take(
                LayerName::User,
                self.read(&Target::User).await?,
                &mut layers,
            );
            if up_to != UpTo::User
                && let Some(project) = &context.project_id
            {
                let read = self.read(&Target::Project(project.clone())).await?;
                take(LayerName::Project, read, &mut layers);
            }
        }
        if up_to == UpTo::Conversation {
            let profile = profile_entries(context.applied_profile.as_ref());
            if !context.child
                && let Some(entries) = profile.recommendations
            {
                let name = Some(profile.name.clone());
                layers.push((LayerName::Profile, name, false, entries));
            }
            if let Some(id) = &context.conversation_id {
                let target = Target::Conversation {
                    id: id.clone(),
                    project_id: context.project_id.clone().unwrap_or_default(),
                    child: context.child,
                };
                take(
                    LayerName::Conversation,
                    self.read(&target).await?,
                    &mut layers,
                );
            }
            if !context.child
                && let Some(entries) = profile.requirements
            {
                layers.push((LayerName::Profile, Some(profile.name), true, entries));
            }
        }
        Ok((layers, diagnostics))
    }

    pub async fn resolve(&self, context: &Context, up_to: UpTo) -> Result<Resolution> {
        let (layers, mut diagnostics) = self.layers(context, up_to).await?;
        let layers: Vec<Layer<'_>> = layers
            .iter()
            .map(|(layer, profile, locked, entries)| Layer {
                layer: *layer,
                profile: profile.as_deref(),
                locked: *locked,
                entries,
            })
            .collect();
        let definitions = self.definitions(context.project_id.as_deref());
        let mut resolution = resolve_extensions(&definitions, &layers);
        diagnostics.append(&mut resolution.diagnostics);
        resolution.diagnostics = diagnostics;
        Ok(resolution)
    }

    /// Fields a profile's requirements lock for one extension.
    pub fn locked_fields(applied_profile: Option<&Value>, id: &str) -> Vec<String> {
        let requirements = profile_entries(applied_profile).requirements;
        let Some(entry) = requirements.as_ref().and_then(|r| r.get(id)) else {
            return Vec::new();
        };
        let entry = serde_json::to_value(entry).unwrap_or_default();
        entry
            .get("enabled")
            .map(|_| "enabled".to_owned())
            .into_iter()
            .chain(
                entry["settings"]
                    .as_object()
                    .into_iter()
                    .flat_map(|settings| settings.keys().cloned()),
            )
            .collect()
    }

    /// The entry to store (`None` removes it), or what is wrong with it.
    pub fn validate_entry(
        &self,
        scope: &str,
        save: &SaveEntry,
        project_id: Option<&str>,
    ) -> std::result::Result<Option<Value>, Vec<SettingIssue>> {
        let definitions = self.definitions(project_id);
        let Some(definition) = definitions.iter().find(|d| d.id == save.id) else {
            return Err(vec![SettingIssue {
                code: "unknown-field",
                field: String::new(),
                message: format!("Unknown extension \"{}\".", save.id),
            }]);
        };
        let fields = schema_fields(&definition.settings);
        let (value, mut issues) = validate_settings(&fields, save.settings.as_ref());
        let issue = |field: &str, message: String| SettingIssue {
            code: "invalid-value",
            field: field.to_owned(),
            message,
        };
        for key in value.keys() {
            let Some(field) = fields.get(key) else {
                continue;
            };
            let label = field["label"].as_str().unwrap_or(key);
            if !field_allows_scope(field, scope) {
                let message = format!("\"{label}\" cannot be set at {scope} scope.");
                issues.push(issue(key, message));
            }
            if save.locked.contains(key) {
                let message = format!("\"{label}\" is locked by the agent profile.");
                issues.push(issue(key, message));
            }
        }
        if save.enabled.is_some() && save.locked.iter().any(|l| l == "enabled") {
            let message = "Enablement is locked by the agent profile.".to_owned();
            issues.push(issue("enabled", message));
        }
        if !issues.is_empty() {
            return Err(issues);
        }
        Ok(entry(definition.settings_version, save.enabled, value))
    }

    pub async fn save(
        &self,
        target: &Target,
        expected: Expected,
        save: &SaveEntry,
    ) -> Result<SaveOutcome> {
        let project = match target {
            Target::Project(id) => Some(id.as_str()),
            _ => None,
        };
        match self.validate_entry(target.name(), save, project) {
            Err(issues) => Ok(SaveOutcome::Invalid(issues)),
            Ok(entry) => {
                self.mutate(target, expected, &save.id, move |_| entry)
                    .await
            }
        }
    }

    /// Removes fields of one entry (`enabled` is one), or the whole entry.
    pub async fn reset(
        &self,
        target: &Target,
        expected: Expected,
        id: &str,
        fields: Option<Vec<String>>,
    ) -> Result<SaveOutcome> {
        self.mutate(target, expected, id, move |current| {
            let (current, fields) = (current?, fields?);
            let current = serde_json::to_value(current).ok()?;
            let mut settings = current["settings"].as_object().cloned().unwrap_or_default();
            for field in &fields {
                settings.shift_remove(field);
            }
            let enabled = current["enabled"]
                .as_bool()
                .filter(|_| !fields.iter().any(|f| f == "enabled"));
            entry(current["version"].whole_u64()?, enabled, settings)
        })
        .await
    }

    async fn mutate(
        &self,
        target: &Target,
        expected: Expected,
        id: &str,
        next: impl FnOnce(Option<&ExtensionEntry>) -> Option<Value> + Send,
    ) -> Result<SaveOutcome> {
        let health = self.inner.store.ensure_loaded(target).await?;
        let Some(loaded) = health.loaded() else {
            return Ok(SaveOutcome::Unavailable);
        };
        let entries: Entries =
            serde_json::from_value(loaded.document["extensions"].clone()).unwrap_or_default();
        let project = match target {
            Target::Project(id) => Some(id.as_str()),
            _ => None,
        };
        let definitions = self.definitions(project);
        let definition = |id: &str| definitions.iter().find(|d| d.id == id);
        let stored = entries.get(id);
        // Reset works on the upgraded view of the entry.
        let current = match (stored, definition(id)) {
            (Some(stored), Some(definition)) => {
                let version =
                    serde_json::to_value(stored).unwrap_or_default()["version"].whole_u64();
                if version.is_some_and(|v| v > definition.settings_version) {
                    return Ok(SaveOutcome::ReadOnly(format!(
                        "\"{id}\" settings were saved by a newer version and cannot be changed here."
                    )));
                }
                Some(match upgrade_entry(definition, stored) {
                    EntryUpgrade::Current(entry) => entry,
                    _ => stored.clone(),
                })
            }
            (stored, _) => stored.cloned(),
        };
        let replacement = next(current.as_ref());
        // Other old entries are upgraded with this save.
        let mut upgraded = Map::new();
        for (key, existing) in &entries {
            let entry = match definition(key).map(|d| upgrade_entry(d, existing)) {
                Some(EntryUpgrade::Current(entry)) => entry,
                _ => existing.clone(),
            };
            let value =
                serde_json::to_value(entry).map_err(|error| ConfigError::msg(error.to_string()))?;
            upgraded.insert(key.clone(), value);
        }
        match replacement {
            Some(entry) => {
                upgraded.insert(id.to_owned(), entry);
            }
            None => {
                upgraded.shift_remove(id);
            }
        }
        let change: crate::store::Change = Box::new(move |mut document| {
            Box::pin(async move {
                document["extensions"] = upgraded.into();
                Ok(document)
            }) as BoxFuture<'static, Result<Value>>
        });
        match self.inner.store.save(target, expected, change).await {
            Ok(saved) => Ok(SaveOutcome::Saved(saved)),
            Err(ConfigError::Conflict) => Ok(SaveOutcome::Conflict),
            Err(ConfigError::Unavailable) => Ok(SaveOutcome::Unavailable),
            Err(error) => Err(error),
        }
    }

    /// Writes a sub-agent's frozen settings into its conversation file, once, at creation.
    pub async fn freeze_for_child(
        &self,
        child: &Target,
        entries: Map<String, Value>,
    ) -> Result<()> {
        if entries.is_empty() {
            return Ok(());
        }
        let document = json!({"schemaVersion": 1, "revision": 1, "extensions": entries});
        self.inner.store.create(child, document).await?;
        Ok(())
    }

    /// Entries holding every non-default value of a resolution, for freezing.
    pub fn freeze_entries(
        &self,
        resolution: &Resolution,
        project_id: Option<&str>,
    ) -> Map<String, Value> {
        let definitions = self.definitions(project_id);
        let mut entries = Map::new();
        for (id, resolved) in &resolution.extensions {
            let Some(definition) = definitions.iter().find(|d| d.id == *id) else {
                continue;
            };
            let settings: Map<String, Value> = resolved
                .fields
                .iter()
                .filter(|(_, field)| field.source.layer.is_some())
                .filter_map(|(key, field)| Some((key.clone(), field.value.clone()?)))
                .collect();
            let enabled = resolved.enabled_source.layer.map(|_| resolved.enabled);
            if let Some(entry) = entry(definition.settings_version, enabled, settings) {
                entries.insert(id.clone(), entry);
            }
        }
        entries
    }
}

fn entry(version: u64, enabled: Option<bool>, settings: Map<String, Value>) -> Option<Value> {
    if enabled.is_none() && settings.is_empty() {
        return None;
    }
    let mut entry = Map::new();
    entry.insert("version".into(), version.into());
    if let Some(enabled) = enabled {
        entry.insert("enabled".into(), enabled.into());
    }
    if !settings.is_empty() {
        entry.insert("settings".into(), settings.into());
    }
    Some(entry.into())
}

#[cfg(test)]
#[path = "tests/service.rs"]
mod tests;
