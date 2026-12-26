//! Scoped JSON documents: read lazily, cached until a save or an explicit reload, written
//! atomically with a revision and digest check. There are no file watchers. Port of
//! `scoped-store/scoped-document-store.ts`.
//!
//! All loads, saves and reloads of one path run in call order. Health is read from memory,
//! and every change of it raises the path's epoch before the operation returns.

use nerve_compat::json::WholeNumber as _;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use async_trait::async_trait;
use futures::future::BoxFuture;
use nerve_storage::files::{
    DirectorySync, Durability, WriteOptions, atomic_write, synchronize_directory, with_path_lock,
};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::error::{ConfigError, Result};
use crate::fence::{Counter, Fence};
use crate::schema::{Issues, escape_pointer};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentIssue {
    /// `missing-required`, `malformed-json`, `unknown-field`, `future-version`,
    /// `invalid-value`, `io-error`, `publication-failed` or `legacy-conversion-required`.
    pub code: String,
    pub pointer: String,
    /// What the schema or a check beyond it says about an invalid value.
    pub message: Option<String>,
}

impl DocumentIssue {
    pub fn new(code: &str, pointer: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            pointer: pointer.into(),
            message: None,
        }
    }
}

/// The document issues of a parse failure.
pub fn issues_of(issues: &Issues) -> Vec<DocumentIssue> {
    issues
        .0
        .iter()
        .flat_map(|issue| {
            let base = issue.pointer();
            if issue.code == "unrecognized_keys" {
                issue
                    .keys
                    .iter()
                    .map(|key| {
                        DocumentIssue::new(
                            "unknown-field",
                            format!("{base}/{}", escape_pointer(key)),
                        )
                    })
                    .collect()
            } else {
                vec![DocumentIssue {
                    message: Some(issue.message.clone()),
                    ..DocumentIssue::new("invalid-value", base)
                }]
            }
        })
        .collect()
}

pub const MISSING: &str = "missing";

pub fn digest_bytes(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

async fn source_digest(path: &Path) -> std::io::Result<String> {
    match tokio::fs::read(path).await {
        Ok(bytes) => Ok(digest_bytes(&bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(MISSING.to_owned()),
        Err(error) => Err(error),
    }
}

/// One loaded document.
#[derive(Debug)]
pub struct Loaded {
    pub path: PathBuf,
    /// Raised on every change of this path's health.
    pub generation: u64,
    pub revision: u64,
    pub digest: String,
    pub document: Value,
}

#[derive(Debug, Clone)]
pub enum Health {
    Ready(Arc<Loaded>),
    MissingOptional(Arc<Loaded>),
    Unavailable {
        path: PathBuf,
        generation: u64,
        issues: Vec<DocumentIssue>,
        schema_version: Option<f64>,
        source_digest: Option<String>,
    },
}

impl Health {
    pub fn loaded(&self) -> Option<&Arc<Loaded>> {
        match self {
            Health::Ready(value) | Health::MissingOptional(value) => Some(value),
            Health::Unavailable { .. } => None,
        }
    }

    pub fn status(&self) -> &'static str {
        match self {
            Health::Ready(_) => "ready",
            Health::MissingOptional(_) => "missing-optional",
            Health::Unavailable { .. } => "unavailable",
        }
    }

    pub fn issues(&self) -> &[DocumentIssue] {
        match self {
            Health::Unavailable { issues, .. } => issues,
            _ => &[],
        }
    }
}

/// Called before the replacement of a document; the result carries the user's trust over to
/// the written bytes.
pub type TrustCommit = Box<dyn FnOnce(PathBuf, Vec<u8>) -> BoxFuture<'static, Result<()>> + Send>;

pub type Change = Box<dyn FnOnce(Value) -> BoxFuture<'static, Result<Value>> + Send>;

/// What a store's documents are.
#[async_trait]
pub trait Documents: Send + Sync + 'static {
    type Scope: Clone + Send + Sync + 'static;

    fn path(&self, scope: &Self::Scope) -> Result<PathBuf>;
    fn required(&self, scope: &Self::Scope) -> bool;
    /// The document a missing optional file stands for, with revision 0.
    fn empty(&self, scope: &Self::Scope) -> Value;
    /// Validates and returns the document in its declared key order.
    fn parse(
        &self,
        input: &Value,
        scope: &Self::Scope,
    ) -> std::result::Result<Value, Vec<DocumentIssue>>;
    fn supported_version(&self) -> u64;
    /// Profile documents have no revision and are written by hand.
    fn revisioned(&self) -> bool {
        true
    }
    /// Run before a file is read, for upgrades. Issues make the scope unavailable.
    async fn before_load(&self, _scope: &Self::Scope) -> Vec<DocumentIssue> {
        Vec::new()
    }
    fn read_disk(&self, input: Value, _scope: &Self::Scope) -> Value {
        input
    }
    fn to_disk(&self, document: Value, _scope: &Self::Scope) -> Value {
        document
    }
    /// Writes a candidate through another owner (the upgrade engine for project files) and
    /// returns the written text. `None` leaves the write to the store.
    async fn persist(
        &self,
        _scope: &Self::Scope,
        _candidate: Candidate<'_>,
    ) -> Option<Result<String>> {
        None
    }
    async fn capture_trust(
        &self,
        _scope: &Self::Scope,
        _path: &Path,
        _source: Option<Vec<u8>>,
    ) -> Result<Option<TrustCommit>> {
        Ok(None)
    }
    /// A generation was activated. An error makes the scope unavailable.
    fn publish(&self, _scope: &Self::Scope, _loaded: &Loaded) -> Result<()> {
        Ok(())
    }
    /// The health of the scope changed, a document or none.
    fn changed(&self, _scope: &Self::Scope) {}
    /// A document was published: loaded, saved, or a missing optional file.
    fn published(&self, _scope: &Self::Scope) {}
}

/// Produces the document to write when the owner of the file is ready for it.
pub struct Candidate<'a> {
    prepare: &'a mut (dyn Preparer + Send),
}

impl Candidate<'_> {
    pub async fn prepare(&mut self) -> Result<Value> {
        self.prepare.prepare().await
    }
}

#[async_trait]
trait Preparer {
    async fn prepare(&mut self) -> Result<Value>;
}

struct Slot {
    health: RwLock<Option<Health>>,
    epoch: Counter,
}

struct Inner<D: Documents> {
    documents: D,
    slots: Mutex<HashMap<PathBuf, Arc<Slot>>>,
}

pub struct ScopedStore<D: Documents> {
    inner: Arc<Inner<D>>,
}

impl<D: Documents> Clone for ScopedStore<D> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

/// The candidate read from disk.
enum Read {
    Document {
        document: Value,
        digest: String,
        missing: bool,
    },
    Issues {
        issues: Vec<DocumentIssue>,
        schema_version: Option<f64>,
        digest: Option<String>,
    },
}

impl Read {
    fn issues(issues: Vec<DocumentIssue>) -> Self {
        Read::Issues {
            issues,
            schema_version: None,
            digest: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Saved {
    pub value: Arc<Loaded>,
    pub durability: DirectorySync,
}

/// What [`ScopedStore::reload_keeping_loaded`] found.
#[derive(Debug, Clone)]
pub struct KeptReload {
    pub health: Health,
    /// The file on disk was not activated; the loaded version stays in force.
    pub rejected: Vec<DocumentIssue>,
    /// Activated although not accepted, because nothing was loaded before.
    pub concerns: Vec<DocumentIssue>,
}

/// Checks a parsed document beyond its schema; issues keep it from replacing a loaded one.
pub type Accept = dyn Fn(&Value) -> Vec<DocumentIssue> + Send + Sync;

/// The revision and digest a client saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expected {
    pub revision: u64,
    pub digest: String,
}

impl<D: Documents> ScopedStore<D> {
    pub fn new(documents: D) -> Self {
        Self {
            inner: Arc::new(Inner {
                documents,
                slots: Mutex::default(),
            }),
        }
    }

    pub fn documents(&self) -> &D {
        &self.inner.documents
    }

    fn key(&self, scope: &D::Scope) -> Result<PathBuf> {
        let path = self.inner.documents.path(scope)?;
        Ok(nerve_storage::paths::normalize(&path))
    }

    fn slot(&self, path: &Path) -> Arc<Slot> {
        self.inner
            .slots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(path.to_path_buf())
            .or_insert_with(|| {
                Arc::new(Slot {
                    health: RwLock::new(None),
                    epoch: Counter::default(),
                })
            })
            .clone()
    }

    fn health(slot: &Slot) -> Option<Health> {
        slot.health
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The loaded health, without any I/O.
    pub fn peek(&self, scope: &D::Scope) -> Option<Health> {
        let path = self.key(scope).ok()?;
        Self::health(&self.slot(&path))
    }

    /// Runs `operation` in the path's queue, to its end even if the caller stops waiting.
    async fn serialize<T: Send + 'static>(
        &self,
        scope: &D::Scope,
        operation: impl FnOnce(Self, D::Scope, PathBuf, Arc<Slot>) -> BoxFuture<'static, Result<T>>
        + Send
        + 'static,
    ) -> Result<T> {
        let path = self.key(scope)?;
        let slot = self.slot(&path);
        // A queue key only, never created on disk; the file write has its own.
        let mut queue = path.clone().into_os_string();
        queue.push(".scoped-publication-lock");
        let store = self.clone();
        let scope = scope.clone();
        // The place in the queue is taken here, in call order.
        let queued = with_path_lock(Path::new(&queue), async move {
            operation(store, scope, path, slot).await
        });
        tokio::spawn(queued)
            .await
            .map_err(|error| ConfigError::msg(error.to_string()))?
    }

    fn set(&self, scope: &D::Scope, slot: &Slot, health: Health) -> Health {
        *slot.health.write().unwrap_or_else(PoisonError::into_inner) = Some(health.clone());
        slot.epoch.bump();
        self.inner.documents.changed(scope);
        if health.loaded().is_some() {
            self.inner.documents.published(scope);
        }
        health
    }

    fn unavailable(
        &self,
        scope: &D::Scope,
        path: &Path,
        slot: &Slot,
        issues: Vec<DocumentIssue>,
        schema_version: Option<f64>,
        source_digest: Option<String>,
    ) -> Health {
        let health = Health::Unavailable {
            path: path.to_path_buf(),
            generation: slot.epoch.get() + 1,
            issues,
            schema_version,
            source_digest,
        };
        self.set(scope, slot, health)
    }

    fn activate(
        &self,
        scope: &D::Scope,
        path: &Path,
        slot: &Slot,
        document: Value,
        digest: String,
        missing: bool,
    ) -> Result<Health> {
        let loaded = Arc::new(Loaded {
            path: path.to_path_buf(),
            generation: slot.epoch.get() + 1,
            revision: document["revision"].whole_u64().unwrap_or(0),
            digest,
            document,
        });
        self.inner.documents.publish(scope, &loaded)?;
        let health = if missing {
            Health::MissingOptional(loaded)
        } else {
            Health::Ready(loaded)
        };
        Ok(self.set(scope, slot, health))
    }

    fn apply(&self, scope: &D::Scope, path: &Path, slot: &Slot, read: Read) -> Health {
        match read {
            Read::Issues {
                issues,
                schema_version,
                digest,
            } => self.unavailable(scope, path, slot, issues, schema_version, digest),
            Read::Document {
                document,
                digest,
                missing,
            } => self
                .activate(scope, path, slot, document, digest, missing)
                .unwrap_or_else(|_| {
                    let issues = vec![DocumentIssue::new("publication-failed", "")];
                    self.unavailable(scope, path, slot, issues, None, None)
                }),
        }
    }

    fn parse(
        &self,
        input: &Value,
        scope: &D::Scope,
    ) -> std::result::Result<Value, Vec<DocumentIssue>> {
        let future = input["schemaVersion"].as_f64().is_some_and(|version| {
            version.fract() == 0.0 && version > self.inner.documents.supported_version() as f64
        });
        if future {
            return Err(vec![DocumentIssue::new("future-version", "/schemaVersion")]);
        }
        self.inner.documents.parse(input, scope)
    }

    async fn read(&self, scope: &D::Scope, path: &Path) -> Read {
        let preparation = self.inner.documents.before_load(scope).await;
        if !preparation.is_empty() {
            return Read::issues(preparation);
        }
        let bytes = match tokio::fs::read(path).await {
            Ok(bytes) => bytes,
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Read::issues(vec![DocumentIssue::new("io-error", "")]);
            }
            Err(_) => {
                if self.inner.documents.required(scope) {
                    return Read::issues(vec![DocumentIssue::new("missing-required", "")]);
                }
                return match self.parse(&self.inner.documents.empty(scope), scope) {
                    Ok(document) if document["revision"].whole_u64().unwrap_or(0) == 0 => {
                        Read::Document {
                            document,
                            digest: MISSING.to_owned(),
                            missing: true,
                        }
                    }
                    _ => Read::issues(vec![DocumentIssue::new("publication-failed", "")]),
                };
            }
        };
        let digest = digest_bytes(&bytes);
        let text = nerve_compat::text::decode_utf8(&bytes);
        // A document with half a surrogate pair is reported as malformed.
        let Ok(input) = serde_json::from_str::<Value>(&text) else {
            return Read::Issues {
                issues: vec![DocumentIssue::new("malformed-json", "")],
                schema_version: None,
                digest: Some(digest),
            };
        };
        let schema_version = input["schemaVersion"].as_f64();
        match self.parse(&self.inner.documents.read_disk(input, scope), scope) {
            Ok(document) => Read::Document {
                document,
                digest,
                missing: false,
            },
            Err(issues) => Read::Issues {
                issues,
                schema_version,
                digest: Some(digest),
            },
        }
    }

    async fn load(&self, scope: &D::Scope, path: &Path, slot: &Slot) -> Health {
        let read = self.read(scope, path).await;
        self.apply(scope, path, slot, read)
    }

    /// Loads once; a loaded scope is never reread here.
    pub async fn ensure_loaded(&self, scope: &D::Scope) -> Result<Health> {
        if let Some(health) = self.peek(scope) {
            return Ok(health);
        }
        self.serialize(scope, |store, scope, path, slot| {
            Box::pin(async move {
                Ok(match Self::health(&slot) {
                    Some(health) => health,
                    None => store.load(&scope, &path, &slot).await,
                })
            })
        })
        .await
    }

    /// Explicit recovery only.
    pub async fn reload(&self, scope: &D::Scope) -> Result<Health> {
        self.serialize(scope, |store, scope, path, slot| {
            Box::pin(async move { Ok(store.load(&scope, &path, &slot).await) })
        })
        .await
    }

    /// Like [`ScopedStore::reload`], but a file that is invalid or not accepted never
    /// replaces a valid loaded document.
    pub async fn reload_keeping_loaded(
        &self,
        scope: &D::Scope,
        accept: Option<Arc<Accept>>,
    ) -> Result<KeptReload> {
        self.serialize(scope, |store, scope, path, slot| {
            Box::pin(async move {
                let read = store.read(&scope, &path).await;
                let issues = match &read {
                    Read::Document { document, .. } => accept
                        .as_ref()
                        .map(|accept| accept(document))
                        .unwrap_or_default(),
                    Read::Issues { issues, .. } => issues.clone(),
                };
                if !issues.is_empty()
                    && let Some(loaded) = Self::health(&slot)
                    && !matches!(loaded, Health::Unavailable { .. })
                {
                    return Ok(KeptReload {
                        health: loaded,
                        rejected: issues,
                        concerns: Vec::new(),
                    });
                }
                let accepted = matches!(read, Read::Document { .. });
                let health = store.apply(&scope, &path, &slot, read);
                Ok(KeptReload {
                    health,
                    rejected: Vec::new(),
                    concerns: if accepted { issues } else { Vec::new() },
                })
            })
        })
        .await
    }

    /// The issues of the file on disk; activates nothing.
    pub async fn inspect(
        &self,
        scope: &D::Scope,
        accept: Option<Arc<Accept>>,
    ) -> Result<Vec<DocumentIssue>> {
        self.serialize(scope, |store, scope, path, _| {
            Box::pin(async move {
                Ok(match store.read(&scope, &path).await {
                    Read::Document { document, .. } => accept
                        .as_ref()
                        .map(|accept| accept(&document))
                        .unwrap_or_default(),
                    Read::Issues { issues, .. } => issues,
                })
            })
        })
        .await
    }

    /// What must still hold for work derived from these loaded scopes to be published.
    pub fn fence(&self, scopes: &[D::Scope], allow_unavailable: bool) -> Result<Fence> {
        let mut fence = Fence::new();
        for scope in scopes {
            let slot = self.slot(&self.key(scope)?);
            fence.watch(&slot.epoch);
            match Self::health(&slot) {
                None => return Err(ConfigError::Unavailable),
                Some(Health::Unavailable { .. }) if !allow_unavailable => {
                    fence.probe(|| false);
                }
                Some(_) => {}
            }
        }
        Ok(fence)
    }

    /// Writes `candidate`, then makes it the loaded document. The owner of the domain
    /// enforces what may change inside `change`.
    pub async fn save(
        &self,
        scope: &D::Scope,
        expected: Expected,
        change: Change,
    ) -> Result<Saved> {
        self.serialize(scope, |store, scope, path, slot| {
            Box::pin(async move {
                let result = store
                    .save_now(&scope, &path, &slot, Some(expected), change)
                    .await;
                if matches!(result, Err(ConfigError::Conflict)) {
                    store.load(&scope, &path, &slot).await;
                }
                result
            })
        })
        .await
    }

    /// Explicit creation; the file must be absent and the revision 1.
    pub async fn create(&self, scope: &D::Scope, input: Value) -> Result<Saved> {
        self.serialize(scope, |store, scope, path, slot| {
            Box::pin(async move {
                let change: Change = Box::new(move |_| Box::pin(async move { Ok(input) }));
                let result = store.save_now(&scope, &path, &slot, None, change).await;
                if matches!(result, Err(ConfigError::Conflict)) {
                    store.load(&scope, &path, &slot).await;
                }
                result
            })
        })
        .await
    }

    /// `expected` is `None` for a creation.
    async fn save_now(
        &self,
        scope: &D::Scope,
        path: &Path,
        slot: &Slot,
        expected: Option<Expected>,
        change: Change,
    ) -> Result<Saved> {
        let revisioned = self.inner.documents.revisioned();
        let current = match &expected {
            None => None,
            Some(expected) => {
                let health = match Self::health(slot) {
                    Some(health) => health,
                    None => self.load(scope, path, slot).await,
                };
                let Some(current) = health.loaded().cloned() else {
                    return Err(ConfigError::Unavailable);
                };
                if current.revision != expected.revision || current.digest != expected.digest {
                    return Err(ConfigError::Conflict);
                }
                // Detect external edits before the writer's own preflight, which would
                // otherwise report an externally corrupted file as unavailable.
                if source_digest(path).await? != expected.digest {
                    return Err(ConfigError::Conflict);
                }
                Some(current)
            }
        };
        let mut preparing = Preparing {
            store: self,
            scope,
            path,
            current,
            expected,
            change: Some(change),
            revisioned,
            candidate: None,
        };
        let persisted = self
            .inner
            .documents
            .persist(
                scope,
                Candidate {
                    prepare: &mut preparing,
                },
            )
            .await;
        let bytes = match persisted {
            Some(text) => text?.into_bytes(),
            None => {
                let source = tokio::fs::read(path).await.ok();
                let disk = preparing.prepare().await?;
                let mut text = nerve_compat::json::stringify_pretty(&disk)
                    .map_err(|error| ConfigError::msg(error.to_string()))?;
                text.push('\n');
                let commit = self
                    .inner
                    .documents
                    .capture_trust(scope, path, source)
                    .await?;
                let options = WriteOptions {
                    mode: Some(0o600),
                    durability: Durability::File,
                };
                atomic_write(path, text.clone().into_bytes(), options).await?;
                if let Some(commit) = commit {
                    commit(path.to_path_buf(), text.clone().into_bytes()).await?;
                }
                text.into_bytes()
            }
        };
        let Some(candidate) = preparing.candidate.take() else {
            return Err(ConfigError::msg("Writer did not prepare document"));
        };
        // No stale execution while directory durability is pending.
        let failed = || vec![DocumentIssue::new("publication-failed", "")];
        self.unavailable(scope, path, slot, failed(), None, None);
        let directory = path.to_path_buf();
        let synced = tokio::task::spawn_blocking(move || synchronize_directory(&directory))
            .await
            .map_err(|error| ConfigError::msg(error.to_string()))?;
        let durability = synced?;
        let health = self
            .activate(scope, path, slot, candidate, digest_bytes(&bytes), false)
            .inspect_err(|_| {
                self.unavailable(scope, path, slot, failed(), None, None);
            })?;
        let value = health.loaded().cloned().ok_or(ConfigError::Unavailable)?;
        Ok(Saved { value, durability })
    }
}

struct Preparing<'a, D: Documents> {
    store: &'a ScopedStore<D>,
    scope: &'a D::Scope,
    path: &'a Path,
    current: Option<Arc<Loaded>>,
    expected: Option<Expected>,
    change: Option<Change>,
    revisioned: bool,
    candidate: Option<Value>,
}

#[async_trait]
impl<D: Documents> Preparer for Preparing<'_, D> {
    async fn prepare(&mut self) -> Result<Value> {
        let expected = self
            .expected
            .as_ref()
            .map_or(MISSING, |expected| expected.digest.as_str());
        if source_digest(self.path).await? != expected {
            return Err(ConfigError::Conflict);
        }
        let change = self
            .change
            .take()
            .ok_or_else(|| ConfigError::msg("Writer did not prepare document"))?;
        let current = self
            .current
            .as_ref()
            .map(|current| current.document.clone())
            .unwrap_or(Value::Null);
        let mut input = change(current).await?;
        if !input.is_object() {
            return Err(ConfigError::msg("Expected document object"));
        }
        let revision = self.current.as_ref().map(|current| current.revision + 1);
        if self.revisioned
            && let Some(revision) = revision
        {
            input["revision"] = revision.into();
        }
        let candidate = self.store.parse(&input, self.scope).map_err(|issues| {
            ConfigError::msg(
                issues
                    .iter()
                    .map(|issue| format!("{} {}", issue.code, issue.pointer))
                    .collect::<Vec<_>>()
                    .join(", "),
            )
        })?;
        if self.revisioned {
            match revision {
                Some(revision) if candidate["revision"].whole_u64() != Some(revision) => {
                    return Err(ConfigError::msg("Invalid document revision"));
                }
                None if candidate["revision"].whole_u64() != Some(1) => {
                    return Err(ConfigError::msg("Created document must have revision one"));
                }
                _ => {}
            }
        }
        self.candidate = Some(candidate.clone());
        Ok(self.store.inner.documents.to_disk(candidate, self.scope))
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
