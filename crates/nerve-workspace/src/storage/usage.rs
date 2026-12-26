//! The storage usage report. A scan walks every managed file, so the last one is kept
//! until a forced refresh or a cleanup invalidates it.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use nerve_contracts::{StorageCategoryKey as Key, StorageUsageResponse};
use nerve_storage::paths::HomePaths;
use serde_json::json;

use super::files::{self, Tally};
use crate::ServiceError;
use crate::launches::logs::now_iso;

const LARGEST_LIMIT: usize = 5;

/// The conversations there are and their titles.
#[async_trait]
pub trait ConversationTitles: Send + Sync {
    async fn list(&self) -> Result<Vec<(String, Option<String>)>, ServiceError>;
}

/// Label, description, cleanable and protected, in report order.
const CATEGORIES: [(Key, &str, &str, bool, bool); 13] = [
    (
        Key::Database,
        "Canonical database",
        "Authoritative Nerve records.",
        false,
        true,
    ),
    (
        Key::Payloads,
        "Conversation files",
        "Retained tool results, sub-agent reports and other conversation-owned files.",
        true,
        false,
    ),
    (
        Key::Images,
        "Images",
        "Durable images managed by Nerve.",
        false,
        false,
    ),
    (Key::Plans, "Plans", "Saved plan documents.", false, false),
    (
        Key::AgentResources,
        "Agent resources",
        "Nerve-managed resources used by agents.",
        false,
        false,
    ),
    (
        Key::Logs,
        "Logs & events",
        "Application, desktop, event, and tool-call logs.",
        true,
        false,
    ),
    (
        Key::CrashReports,
        "Crash reports",
        "Nerve crash reports and Node diagnostic reports.",
        true,
        false,
    ),
    (Key::Cache, "Cache", "Disposable cached data.", true, false),
    (
        Key::TemporaryFiles,
        "Temporary files",
        "Scratch files that can be safely removed.",
        true,
        false,
    ),
    (
        Key::Migrations,
        "Migrations",
        "Migration ledger and reports retained for storage integrity.",
        false,
        false,
    ),
    (
        Key::Backups,
        "Backups",
        "Retained Nerve-home backups that require manual removal.",
        false,
        false,
    ),
    (
        Key::ConfigurationIdentity,
        "Configuration & identity",
        "Configuration, credentials, TLS identity, and daemon metadata.",
        false,
        true,
    ),
    (
        Key::Other,
        "Other",
        "Unrecognized readable files under the Nerve home.",
        false,
        false,
    ),
];

/// `application-YYYY-MM-DD.jsonl` or `desktop-…`: the date.
pub(super) fn log_date(name: &str) -> Option<&str> {
    let rest = name
        .strip_prefix("application-")
        .or_else(|| name.strip_prefix("desktop-"))?;
    let date = rest.strip_suffix(".jsonl")?;
    let shaped = date.len() == 10
        && date.bytes().enumerate().all(|(at, byte)| match at {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        });
    shaped.then_some(date)
}

#[derive(Default)]
struct Cache {
    value: Option<StorageUsageResponse>,
    generation: u64,
    scans: u64,
}

struct Inner {
    paths: HomePaths,
    conversations: Arc<dyn ConversationTitles>,
    cache: Mutex<Cache>,
    /// One scan at a time.
    scanning: tokio::sync::Mutex<()>,
}

#[derive(Clone)]
pub struct StorageUsage(Arc<Inner>);

fn name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn sqlite_paths(paths: &HomePaths) -> [std::path::PathBuf; 3] {
    ["", "-wal", "-shm"].map(|suffix| {
        let mut path = paths.sqlite.clone().into_os_string();
        path.push(suffix);
        path.into()
    })
}

struct Scanned {
    totals: HashMap<Key, Tally>,
    database: [Option<u64>; 3],
    conversations: Vec<(String, u64)>,
    log_files: Vec<(String, Option<u64>)>,
}

fn walk(paths: &HomePaths) -> Scanned {
    let mut totals: HashMap<Key, Tally> = HashMap::new();
    let mut add = |key: Key, tally: Tally| totals.entry(key).or_default().add(tally);

    let sqlite = sqlite_paths(paths);
    let database = [0, 1, 2].map(|at| files::file_size(&sqlite[at]));
    add(
        Key::Database,
        Tally {
            bytes: database.iter().flatten().sum(),
            files: database.iter().flatten().count() as u64,
        },
    );
    let conversations = files::scan(&paths.conversations, &HashSet::new());
    add(Key::Payloads, conversations.total);
    let logs = files::scan(&paths.logs, &HashSet::new());
    add(Key::Logs, logs.total);
    for (key, path) in [
        (Key::Images, &paths.images),
        (Key::Plans, &paths.plans),
        (Key::AgentResources, &paths.agent),
        (Key::CrashReports, &paths.crashes),
        (Key::Cache, &paths.cache),
        (Key::TemporaryFiles, &paths.tmp),
        (Key::Migrations, &paths.migrations),
        (Key::Backups, &paths.backups),
        (Key::ConfigurationIdentity, &paths.config),
        (Key::ConfigurationIdentity, &paths.secrets),
        (Key::ConfigurationIdentity, &paths.tls),
    ] {
        add(key, files::size_of(path));
    }
    add(
        Key::ConfigurationIdentity,
        files::paths_size([paths.manifest.as_path(), paths.daemon.as_path()]),
    );
    let known_data: HashSet<String> = sqlite
        .iter()
        .chain([&paths.conversations, &paths.images, &paths.plans])
        .map(|path| name(path))
        .collect();
    add(Key::Other, files::scan(&paths.data, &known_data).total);
    let known_root: HashSet<String> = [
        &paths.data,
        &paths.config,
        &paths.secrets,
        &paths.tls,
        &paths.tmp,
        &paths.cache,
        &paths.logs,
        &paths.crashes,
        &paths.migrations,
        &paths.backups,
        &paths.agent,
        &paths.manifest,
        &paths.daemon,
    ]
    .into_iter()
    .map(|path| name(path))
    .collect();
    add(Key::Other, files::scan(&paths.home, &known_root).total);

    Scanned {
        totals,
        database,
        conversations: conversations
            .directories
            .into_iter()
            .map(|(name, tally)| (name, tally.bytes))
            .collect(),
        log_files: logs.root_files,
    }
}

impl StorageUsage {
    pub fn new(paths: HomePaths, conversations: Arc<dyn ConversationTitles>) -> Self {
        Self(Arc::new(Inner {
            paths,
            conversations,
            cache: Mutex::default(),
            scanning: tokio::sync::Mutex::default(),
        }))
    }

    pub fn paths(&self) -> &HomePaths {
        &self.0.paths
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Cache> {
        self.0.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn invalidate(&self) {
        let mut cache = self.lock();
        cache.value = None;
        cache.generation += 1;
    }

    pub async fn compute(&self, force: bool) -> Result<StorageUsageResponse, ServiceError> {
        let seen = {
            let cache = self.lock();
            if let Some(value) = cache.value.as_ref().filter(|_| !force) {
                return Ok(value.clone());
            }
            cache.scans
        };
        let _scanning = self.0.scanning.lock().await;
        let generation = {
            let cache = self.lock();
            // A scan that finished while this one waited answers it too.
            if let Some(value) = cache.value.as_ref().filter(|_| cache.scans != seen) {
                return Ok(value.clone());
            }
            cache.generation
        };
        let value = self.scan().await?;
        let mut cache = self.lock();
        // An invalidated scan still answers its caller, but is not kept.
        if generation == cache.generation {
            cache.value = Some(value.clone());
            cache.scans += 1;
        }
        Ok(value)
    }

    async fn scan(&self) -> Result<StorageUsageResponse, ServiceError> {
        let internal = |error: &dyn std::fmt::Display| ServiceError::internal(error.to_string());
        let paths = self.0.paths.clone();
        let scanned = tokio::task::spawn_blocking(move || walk(&paths))
            .await
            .map_err(|error| internal(&error))?;
        let tally = |key: Key| scanned.totals.get(&key).copied().unwrap_or_default();

        let mut categories = Vec::new();
        let mut total_bytes = 0;
        for (key, label, description, cleanable, protected) in CATEGORIES {
            let used = tally(key);
            if used.bytes == 0 {
                continue;
            }
            total_bytes += used.bytes;
            categories.push(json!({
                "key": key,
                "label": label,
                "description": description,
                "cleanable": cleanable,
                "protected": protected,
                "fileCount": used.files,
                "bytes": used.bytes,
            }));
        }

        let listed = self.0.conversations.list().await?;
        let mut sizes = Vec::new();
        for (segment, bytes) in &scanned.conversations {
            if !nerve_storage::paths::is_owner_segment(segment) {
                return Err(ServiceError::internal(format!(
                    "Invalid managed owner path segment '{segment}'."
                )));
            }
            // The folder is named after the conversation, prefix included.
            sizes.push((segment.clone(), *bytes));
        }
        sizes.sort_by_key(|size| std::cmp::Reverse(size.1));
        let titles: HashMap<&str, Option<&str>> = listed
            .iter()
            .map(|(id, title)| (id.as_str(), title.as_deref()))
            .collect();
        let largest: Vec<_> = sizes
            .iter()
            .take(LARGEST_LIMIT)
            .map(|(id, bytes)| {
                let title = titles.get(id.as_str()).copied().flatten();
                json!({ "conversationId": id, "title": title, "bytes": bytes })
            })
            .collect();

        let dated: Vec<u64> = scanned
            .log_files
            .iter()
            .filter(|(name, _)| log_date(name).is_some())
            .map(|(_, size)| size.unwrap_or(0))
            .collect();
        let rotated = scanned
            .log_files
            .iter()
            .find(|(name, _)| name == "events.jsonl.1")
            .and_then(|(_, size)| *size)
            .unwrap_or(0);
        let target = |target: &str, bytes: u64, items: u64, estimate: &str| json!({ "target": target, "bytes": bytes, "itemCount": items, "estimate": estimate });
        let whole = |name: &str, key: Key| {
            let used = tally(key);
            target(name, used.bytes, used.files, "exact")
        };
        let targets = [
            target(
                "conversations",
                tally(Key::Payloads).bytes,
                listed.len() as u64,
                "upTo",
            ),
            target("datedLogs", dated.iter().sum(), dated.len() as u64, "upTo"),
            target("rotatedEventLog", rotated, u64::from(rotated > 0), "exact"),
            whole("crashReports", Key::CrashReports),
            whole("cache", Key::Cache),
            whole("tmp", Key::TemporaryFiles),
        ];
        let [db, wal, shm] = scanned.database.map(|size| size.unwrap_or(0));
        serde_json::from_value(json!({
            "homeDir": self.0.paths.home.to_string_lossy(),
            "generatedAt": now_iso(),
            "totalBytes": total_bytes,
            "categories": categories,
            "cleanupTargets": targets,
            "database": { "dbBytes": db, "walBytes": wal, "shmBytes": shm },
            "conversations": { "total": sizes.len(), "largest": largest },
        }))
        .map_err(|error| internal(&error))
    }
}
