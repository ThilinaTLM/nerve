//! Lazy, per-file upgrades of project configuration. Nothing here scans projects or watches
//! files. Port of `project-migration.ts`.

pub mod convert;
pub mod files;
mod legacy;
pub mod types;

use nerve_compat::json::WholeNumber as _;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};

use futures::future::BoxFuture;
use indexmap::IndexMap;
use nerve_contracts::TrustedResourceKind;
use nerve_storage::files::{Durability, WriteOptions, atomic_write};
use serde_json::{Value, json};

use crate::error::{ConfigError, Result};
use crate::schema::Issues;
use crate::store::digest_bytes;
use crate::trust::TrustStore;
pub(crate) use files::link_free_path;
use files::{FileLock, project_path, quarantine, read_bytes};
pub use legacy::find_legacy_files;

/// Why a file cannot be used; the message is shown to the user.
#[derive(Debug, Clone)]
pub struct Unusable(pub String);

impl From<Issues> for Unusable {
    /// One readable line naming the first issue.
    fn from(issues: Issues) -> Self {
        let Some(first) = issues.0.first() else {
            return Self("Project configuration is invalid.".to_owned());
        };
        let at = first.path.join(".");
        let prefix = if at.is_empty() {
            String::new()
        } else {
            format!("{at}: ")
        };
        let more = if issues.0.len() > 1 {
            format!(" (+{} more)", issues.0.len() - 1)
        } else {
            String::new()
        };
        Self(format!("{prefix}{}{more}", first.message))
    }
}

impl From<ConfigError> for Unusable {
    fn from(error: ConfigError) -> Self {
        Self(error.to_string())
    }
}

/// One kind of project file and its version chain.
pub trait ProjectType: Send + Sync {
    fn id(&self) -> &str;
    fn label(&self) -> &str;
    fn reset_description(&self) -> &str;
    fn fallback_description(&self) -> Option<&str> {
        None
    }
    /// Relative to the project's `.nerve` directory.
    fn path(&self) -> &str;
    fn current_version(&self) -> u64;
    /// The version field and the version of a file without it.
    fn version(&self) -> (&str, u64);
    /// Approval of the bytes matters for this kind.
    fn trust_kind(&self) -> Option<TrustedResourceKind> {
        None
    }
    fn decode(&self, text: &str) -> std::result::Result<Value, Unusable> {
        nerve_compat::json::parse(text).map_err(|error| Unusable(error.to_string()))
    }
    /// The step from `version` to the next one.
    fn migrate(&self, version: u64, value: Value) -> std::result::Result<Value, Unusable>;
    fn validate(&self, value: &Value) -> std::result::Result<Value, Unusable>;
    fn encode(&self, value: &Value) -> Result<String> {
        let mut text = nerve_compat::json::stringify_pretty(value)
            .map_err(|error| ConfigError::msg(error.to_string()))?;
        text.push('\n');
        Ok(text)
    }
    /// The value of a missing or unusable file.
    fn fallback(&self) -> Value;
    /// `None` removes the file.
    fn reset(&self) -> Option<Value>;
    fn upgrade_notice(&self, _raw: &Value) -> Option<String> {
        None
    }
    /// Names of files older releases wrote, relative to `.nerve`.
    fn legacy_files(&self) -> Vec<String> {
        Vec::new()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub id: String,
    pub directory: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Classification {
    Healthy,
    Migrated,
    Corrupted,
    Incompatible,
}

impl Classification {
    fn name(self) -> &'static str {
        match self {
            Self::Healthy => "healthy",
            Self::Migrated => "migrated",
            Self::Corrupted => "corrupted",
            Self::Incompatible => "incompatible",
        }
    }

    pub fn usable(self) -> bool {
        matches!(self, Self::Healthy | Self::Migrated)
    }
}

#[derive(Debug, Clone)]
pub struct Loaded {
    pub value: Value,
    pub classification: Classification,
    pub path: PathBuf,
    pub source_digest: Option<String>,
}

/// What a transaction wants done with the file.
#[derive(Debug, Clone)]
pub enum Mutation {
    Keep,
    Write(Value),
    Remove,
}

/// A replacement bound to the bytes it was computed from (`missing` for no file).
#[derive(Debug, Clone)]
pub struct Repair {
    pub value: Value,
    pub source_digest: String,
}

/// `(project id, type, path)`.
type IssueKey = (String, String, String);

type HealthListener = dyn Fn(&str, Value) + Send + Sync;

struct Inner {
    home: PathBuf,
    trust: Option<TrustStore>,
    types: RwLock<BTreeMap<String, Arc<dyn ProjectType>>>,
    issues: Mutex<IndexMap<IssueKey, Value>>,
    legacy_patterns: Mutex<BTreeMap<String, BTreeSet<String>>>,
    changed: RwLock<Vec<Arc<HealthListener>>>,
}

/// Cloning shares the registry and the health list.
#[derive(Clone)]
pub struct ProjectMigration {
    inner: Arc<Inner>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

async fn write_bytes(path: &Path, text: &str) -> Result<()> {
    let options = WriteOptions {
        mode: Some(0o600),
        durability: Durability::File,
    };
    atomic_write(path, text.as_bytes().to_vec(), options).await?;
    Ok(())
}

impl ProjectMigration {
    pub fn new(home: impl Into<PathBuf>, trust: Option<TrustStore>) -> Self {
        Self {
            inner: Arc::new(Inner {
                home: home.into(),
                trust,
                types: RwLock::default(),
                issues: Mutex::default(),
                legacy_patterns: Mutex::default(),
                changed: RwLock::default(),
            }),
        }
    }

    pub fn register(&self, kind: Arc<dyn ProjectType>) {
        self.inner
            .types
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(kind.id().to_owned(), kind);
    }

    pub fn registered(&self, id: &str) -> Result<Arc<dyn ProjectType>> {
        self.inner
            .types
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .cloned()
            .ok_or_else(|| ConfigError::msg(format!("Unknown project configuration type: {id}")))
    }

    /// `listener` gets the project id and its `ProjectConfigurationHealth` on every change.
    pub fn on_health_changed(&self, listener: impl Fn(&str, Value) + Send + Sync + 'static) {
        self.inner
            .changed
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Arc::new(listener));
    }

    /// The project's `ProjectConfigurationHealth`.
    pub fn health(&self, project_id: &str) -> Value {
        let issues: Vec<Value> = lock(&self.inner.issues)
            .iter()
            .filter(|((project, ..), _)| project == project_id)
            .map(|(_, issue)| issue.clone())
            .collect();
        json!({"projectId": project_id, "issues": issues})
    }

    fn publish_health(&self, project_id: &str) {
        let health = self.health(project_id);
        let listeners = self
            .inner
            .changed
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        for listener in listeners {
            listener(project_id, health.clone());
        }
    }

    fn record(
        &self,
        project: &Project,
        kind: &dyn ProjectType,
        path: &Path,
        classification: Classification,
        reason: Option<String>,
        reset_allowed: bool,
    ) {
        let path = path.to_string_lossy().into_owned();
        let key = (project.id.clone(), kind.id().to_owned(), path.clone());
        let changed = {
            let mut issues = lock(&self.inner.issues);
            let previous = issues.get(&key).cloned();
            let count = issues.len();
            issues.retain(|other, issue| {
                *other == key
                    || other.0 != key.0
                    || other.1 != key.1
                    || issue["classification"] == "legacy"
            });
            let removed_other = issues.len() != count;
            // A successful upgrade stays listed until an explicit reload.
            if classification == Classification::Healthy
                && previous
                    .as_ref()
                    .is_some_and(|issue| issue["classification"] == "migrated")
            {
                return;
            }
            if classification == Classification::Healthy {
                issues.shift_remove(&key);
            } else {
                let migrated = classification == Classification::Migrated;
                let mut message = reason.unwrap_or_else(|| {
                    if migrated {
                        "Project configuration was upgraded.".to_owned()
                    } else {
                        "Project configuration is invalid.".to_owned()
                    }
                });
                if let Some(fallback) = kind.fallback_description().filter(|_| !migrated) {
                    message = format!("{message} {fallback}");
                }
                issues.insert(
                    key.clone(),
                    json!({
                        "projectId": project.id,
                        "type": kind.id(),
                        "label": kind.label(),
                        "resetDescription": kind.reset_description(),
                        "path": path,
                        "classification": classification.name(),
                        "message": message,
                        "resetOffered": classification == Classification::Corrupted && reset_allowed,
                    }),
                );
            }
            removed_other || previous.as_ref() != issues.get(&key)
        };
        if changed {
            self.publish_health(&project.id);
        }
    }

    /// Lists old files and keeps their one notice current.
    async fn record_legacy(
        &self,
        project: &Project,
        declared: Vec<String>,
    ) -> Result<Vec<PathBuf>> {
        let patterns: Vec<String> = {
            let registered: Vec<String> = self
                .inner
                .types
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .values()
                .flat_map(|kind| kind.legacy_files())
                .collect();
            let mut all = lock(&self.inner.legacy_patterns);
            let patterns = all.entry(project.id.clone()).or_default();
            patterns.extend(declared);
            patterns.extend(registered);
            patterns.iter().cloned().collect()
        };
        let files = find_legacy_files(&project.directory, &patterns).await?;
        let key = (project.id.clone(), "legacy-files".to_owned(), String::new());
        let changed = {
            let mut issues = lock(&self.inner.issues);
            let previous = issues.get(&key).cloned();
            if files.is_empty() {
                issues.shift_remove(&key);
            } else {
                let root = std::path::absolute(&project.directory)?.join(".nerve");
                issues.insert(
                    key.clone(),
                    json!({
                        "projectId": project.id,
                        "type": "legacy-files",
                        "label": "Old project settings",
                        "path": root.to_string_lossy(),
                        "classification": "legacy",
                        "files": files.iter().map(|file| file.to_string_lossy()).collect::<Vec<_>>(),
                        "message": "Project settings from an older Nerve weren't imported; configure them again.",
                        "resetDescription": "",
                        "resetOffered": false,
                    }),
                );
            }
            previous.as_ref() != issues.get(&key)
        };
        if changed {
            self.publish_health(&project.id);
        }
        Ok(files)
    }

    async fn remove_legacy(&self, project: &Project, confirmed: bool) -> Result<()> {
        if !confirmed {
            return Err(ConfigError::msg("Removing old files requires confirmation"));
        }
        let files = self.record_legacy(project, Vec::new()).await?;
        let result = self.remove_files(project, &files).await;
        self.record_legacy(project, Vec::new()).await?;
        result
    }

    /// All or nothing: locks all, backs all up, rechecks all, then deletes.
    async fn remove_files(&self, project: &Project, files: &[PathBuf]) -> Result<()> {
        let root = std::path::absolute(&project.directory)?.join(".nerve");
        let mut locks = Vec::new();
        let mut originals = Vec::new();
        for file in files {
            // Revalidate confinement and reject links before any destructive operation.
            let local = file.strip_prefix(&root).unwrap_or(file);
            let path = project_path(&project.directory, local).await?;
            let is_file = tokio::fs::symlink_metadata(file).await?.is_file();
            if path != link_free_path(&project.directory, local).await? || !is_file {
                return Err(ConfigError::msg(
                    "Remove legacy links manually before retrying",
                ));
            }
            locks.push(FileLock::acquire(&path).await?);
            if let Some(source) = read_bytes(&path).await? {
                originals.push((path, source));
            }
        }
        for (path, source) in &originals {
            quarantine(&self.inner.home, &project.id, path, source).await?;
        }
        for (path, source) in &originals {
            if read_bytes(path).await?.as_ref() != Some(source) {
                return Err(ConfigError::msg(
                    "Old files changed; reload before removing",
                ));
            }
        }
        for (path, _) in &originals {
            tokio::fs::remove_file(path).await?;
        }
        Ok(())
    }

    fn corrupted(
        &self,
        project: &Project,
        kind: &dyn ProjectType,
        path: PathBuf,
        reason: String,
        source: Option<&[u8]>,
        reset_allowed: bool,
    ) -> Loaded {
        self.record(
            project,
            kind,
            &path,
            Classification::Corrupted,
            Some(reason),
            reset_allowed,
        );
        Loaded {
            value: kind.fallback(),
            classification: Classification::Corrupted,
            path,
            source_digest: source.map(digest_bytes),
        }
    }

    /// Reads a file, upgrading it on disk first when it is of an older version.
    pub async fn load(&self, project: &Project, kind: &dyn ProjectType) -> Loaded {
        let intended = project.directory.join(".nerve").join(kind.path());
        let located = async {
            self.record_legacy(project, kind.legacy_files()).await?;
            project_path(&project.directory, Path::new(kind.path())).await
        };
        let path = match located.await {
            Ok(path) => path,
            Err(error) => {
                return self.corrupted(project, kind, intended, error.to_string(), None, false);
            }
        };
        for _ in 0..4 {
            let source = match read_bytes(&path).await {
                Ok(source) => source,
                Err(error) => {
                    return self.corrupted(project, kind, path, error.to_string(), None, true);
                }
            };
            let Some(source) = source else {
                self.record(project, kind, &path, Classification::Healthy, None, true);
                return Loaded {
                    value: kind.fallback(),
                    classification: Classification::Healthy,
                    path,
                    source_digest: None,
                };
            };
            match self.upgrade(project, kind, &path, &source).await {
                Ok(Some(loaded)) => return loaded,
                // The file changed underneath: read the new bytes.
                Ok(None) => {}
                Err(error) => {
                    return self.corrupted(project, kind, path, error.0, Some(&source), true);
                }
            }
        }
        let reason = "Configuration kept changing; reload before retrying.".to_owned();
        self.corrupted(project, kind, path, reason, None, true)
    }

    async fn upgrade(
        &self,
        project: &Project,
        kind: &dyn ProjectType,
        path: &Path,
        source: &[u8],
    ) -> std::result::Result<Option<Loaded>, Unusable> {
        let text = std::str::from_utf8(source).map_err(|_| {
            Unusable("Non-UTF8 configuration; original bytes were preserved".to_owned())
        })?;
        let raw = kind.decode(text)?;
        let Some(object) = raw.as_object() else {
            return Err(Unusable("Expected a configuration object".to_owned()));
        };
        let (field, absent) = kind.version();
        let version = match object.get(field) {
            None => Some(absent as f64),
            Some(value) => value.as_f64(),
        };
        let version = match version {
            Some(v) if v.fract() == 0.0 && (1.0..=9_007_199_254_740_991.0).contains(&v) => v as u64,
            _ => return Err(Unusable("Unrecognisable configuration version".to_owned())),
        };
        if version > kind.current_version() {
            let reason = "This configuration requires a newer Nerve version. Upgrade to use it; the file is read-only.";
            self.record(
                project,
                kind,
                path,
                Classification::Incompatible,
                Some(reason.to_owned()),
                true,
            );
            return Ok(Some(Loaded {
                value: kind.fallback(),
                classification: Classification::Incompatible,
                path: path.to_path_buf(),
                source_digest: None,
            }));
        }
        let mut value = raw.clone();
        value[field] = version.into();
        for next in version..kind.current_version() {
            value = kind.migrate(next, value)?;
            if value[field].whole_u64() != Some(next + 1) {
                return Err(Unusable(
                    "Migrator did not advance exactly one version".to_owned(),
                ));
            }
        }
        let validated = kind.validate(&value)?;
        let mut loaded = Loaded {
            value: validated,
            classification: Classification::Healthy,
            path: path.to_path_buf(),
            source_digest: Some(digest_bytes(source)),
        };
        // Writing would put U+FFFD where the file holds half a surrogate pair, so reading
        // never writes such a file; the next save does.
        let replaced = matches!(
            nerve_compat::json::replace_lone_surrogates(text),
            std::borrow::Cow::Owned(_)
        );
        if version == kind.current_version() || replaced {
            self.record(project, kind, path, Classification::Healthy, None, true);
            return Ok(Some(loaded));
        }
        let _lock = FileLock::acquire(path).await?;
        let notice = kind.upgrade_notice(&raw);
        let mut message = notice
            .as_ref()
            .map(|notice| format!("Project configuration was upgraded. {notice}"));
        let carry = match (&self.inner.trust, kind.trust_kind()) {
            (Some(trust), Some(trust_kind)) => {
                trust.capture(trust_kind, Some(&project.id), path, Some(source))?
            }
            _ => None,
        };
        quarantine(&self.inner.home, &project.id, path, source).await?;
        if read_bytes(path).await?.as_deref() != Some(source) {
            return Ok(None);
        }
        let written = kind.encode(&loaded.value)?;
        write_bytes(path, &written).await?;
        if read_bytes(path).await?.as_deref() != Some(written.as_bytes()) {
            return Ok(None);
        }
        if let Some(carry) = carry
            && let Err(error) = carry.commit(path, written.as_bytes()).await
        {
            let tail = notice.map_or(String::new(), |notice| format!(" {notice}"));
            message = Some(format!(
                "Configuration was upgraded, but trust could not be carried over; review it before approving: {error}{tail}"
            ));
        }
        self.record(project, kind, path, Classification::Migrated, message, true);
        loaded.classification = Classification::Migrated;
        loaded.source_digest = Some(digest_bytes(written.as_bytes()));
        Ok(Some(loaded))
    }

    /// Forgets the issues of the type, then loads it again.
    pub async fn reload(&self, project: &Project, kind: &dyn ProjectType) -> Loaded {
        lock(&self.inner.issues)
            .retain(|(project_id, id, _), _| *project_id != project.id || id != kind.id());
        let loaded = self.load(project, kind).await;
        self.publish_health(&project.id);
        loaded
    }

    fn assert_writable(kind: &dyn ProjectType, classification: Classification) -> Result<()> {
        if classification.usable() {
            return Ok(());
        }
        let remedy = if classification == Classification::Corrupted {
            " or use confirmed reset"
        } else {
            " or upgrade Nerve"
        };
        Err(ConfigError::Coded {
            status: 409,
            code: "PROJECT_CONFIGURATION_UNAVAILABLE",
            message: format!(
                "{} are invalid or incompatible. Reload after fixing the file{remedy}; saving cannot overwrite the original.",
                kind.label()
            ),
            retryable: false,
        })
    }

    fn conflict(message: &str) -> ConfigError {
        ConfigError::Coded {
            status: 409,
            code: "PROJECT_CONFIGURATION_CONFLICT",
            message: message.to_owned(),
            retryable: false,
        }
    }

    /// The only way a feature writes a project file; fallback values are never writable.
    /// Writes are made on the user's behalf: trusted bytes stay trusted and a new file is
    /// trusted, unless `carry_trust` is off. `mutate` returns its result and what to write.
    pub async fn transact<'a, R: Send + 'a>(
        &self,
        project: &Project,
        kind: &dyn ProjectType,
        mutate: impl FnOnce(Value) -> BoxFuture<'a, Result<(R, Mutation)>> + Send,
        carry_trust: bool,
    ) -> Result<R> {
        let first = self.load(project, kind).await;
        Self::assert_writable(kind, first.classification)?;
        let path = project_path(&project.directory, Path::new(kind.path())).await?;
        let _lock = FileLock::acquire(&path).await?;
        let before = read_bytes(&path).await?;
        let current = self.load(project, kind).await;
        Self::assert_writable(kind, current.classification)?;
        // A version change after the lock must be reloaded outside it.
        if current.classification != Classification::Healthy {
            return Err(Self::conflict(
                "Configuration changed; reload before editing.",
            ));
        }
        let (result, mutation) = mutate(current.value).await?;
        if matches!(mutation, Mutation::Keep) {
            return Ok(result);
        }
        if read_bytes(&path).await? != before {
            return Err(Self::conflict(
                "Configuration changed during editing; reload before retrying.",
            ));
        }
        match mutation {
            Mutation::Keep => {}
            Mutation::Remove => {
                if let Some(before) = &before {
                    quarantine(&self.inner.home, &project.id, &path, before).await?;
                }
                self.revoke(project, kind, &path).await?;
                if before.is_some() {
                    tokio::fs::remove_file(&path).await?;
                }
            }
            Mutation::Write(value) => {
                let value = kind
                    .validate(&value)
                    .map_err(|error| ConfigError::msg(error.0))?;
                let carry = match (&self.inner.trust, kind.trust_kind()) {
                    (Some(trust), Some(trust_kind)) if carry_trust => {
                        trust.capture(trust_kind, Some(&project.id), &path, before.as_deref())?
                    }
                    _ => None,
                };
                let written = kind.encode(&value)?;
                write_bytes(&path, &written).await?;
                if let Some(carry) = carry {
                    carry.commit(&path, written.as_bytes()).await?;
                }
            }
        }
        Ok(result)
    }

    async fn revoke(&self, project: &Project, kind: &dyn ProjectType, path: &Path) -> Result<()> {
        if let (Some(trust), Some(trust_kind)) = (&self.inner.trust, kind.trust_kind()) {
            let paths = vec![path.to_string_lossy().into_owned()];
            trust
                .revoke(trust_kind, Some(project.id.clone()), paths)
                .await?;
        }
        Ok(())
    }

    /// Confirmed reset of a corrupted file, or a repair of a file that is not incompatible.
    /// Neither grants trust to the new bytes.
    pub async fn reset(
        &self,
        project: &Project,
        kind: &dyn ProjectType,
        confirmed: bool,
        repair: Option<Repair>,
    ) -> Result<Loaded> {
        if !confirmed {
            return Err(ConfigError::msg("Reset requires confirmation"));
        }
        let loaded = self.load(project, kind).await;
        if loaded.classification == Classification::Incompatible
            || (repair.is_none() && loaded.classification != Classification::Corrupted)
        {
            return Err(ConfigError::msg(
                "Only corrupted configuration can be reset; incompatible files are read-only",
            ));
        }
        let path = project_path(&project.directory, Path::new(kind.path())).await?;
        let Some(source) = read_bytes(&loaded.path).await? else {
            if let Some(repair) = repair {
                if repair.source_digest != "missing" {
                    return Err(ConfigError::msg(
                        "Configuration changed; reload before repairing",
                    ));
                }
                let value = repair.value;
                self.transact(
                    project,
                    kind,
                    move |_| Box::pin(async move { Ok(((), Mutation::Write(value))) }),
                    false,
                )
                .await?;
            }
            return Ok(self.reload(project, kind).await);
        };
        let digest = digest_bytes(&source);
        if repair.as_ref().is_some_and(|r| r.source_digest != digest) {
            return Err(ConfigError::msg(
                "Configuration changed; reload before repairing",
            ));
        }
        let changed = || ConfigError::msg("Configuration changed; reload before resetting");
        if loaded.source_digest.as_ref() != Some(&digest) {
            return Err(changed());
        }
        {
            let _lock = FileLock::acquire(&path).await?;
            quarantine(&self.inner.home, &project.id, &loaded.path, &source).await?;
            if read_bytes(&path).await?.as_ref() != Some(&source) {
                return Err(changed());
            }
            self.revoke(project, kind, &path).await?;
            let replacement = match repair {
                Some(repair) => Some(
                    kind.validate(&repair.value)
                        .map_err(|error| ConfigError::msg(error.0))?,
                ),
                None => kind.reset(),
            };
            if read_bytes(&path).await?.as_ref() != Some(&source) {
                return Err(changed());
            }
            // Deliberately no trust carry-over on reset.
            match replacement {
                None => tokio::fs::remove_file(&path).await?,
                Some(value) => {
                    let value = kind
                        .validate(&value)
                        .map_err(|error| ConfigError::msg(error.0))?;
                    write_bytes(&path, &kind.encode(&value)?).await?;
                }
            }
        }
        Ok(self.reload(project, kind).await)
    }

    /// The `ResolveProjectConfiguration` request. The caller reloads what depends on the type.
    pub async fn resolve(
        &self,
        project: &Project,
        kind: &str,
        action: &str,
        confirmed: bool,
    ) -> Result<Value> {
        if kind == "legacy-files" {
            match action {
                "remove-legacy" => self.remove_legacy(project, confirmed).await?,
                "reload" => {
                    self.record_legacy(project, Vec::new()).await?;
                }
                _ => return Err(ConfigError::msg("Legacy files cannot be reset")),
            }
            return Ok(self.health(&project.id));
        }
        let kind = self.registered(kind)?;
        match action {
            "reset" => {
                self.reset(project, kind.as_ref(), confirmed, None).await?;
            }
            "reload" => {
                self.reload(project, kind.as_ref()).await;
            }
            _ => {
                return Err(ConfigError::msg(
                    "Remove old files is only available for legacy notices",
                ));
            }
        }
        Ok(self.health(&project.id))
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
