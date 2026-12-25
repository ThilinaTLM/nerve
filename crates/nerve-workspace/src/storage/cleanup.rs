//! Runs a storage cleanup, target by target.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nerve_compat::date;
use nerve_contracts::{
    MaintenanceResult, PruneProjectConversationsRequest, StorageCleanupRequest,
    StorageCleanupResultType, StorageCleanupResultTypeOutcome as Outcome,
    StorageCleanupTarget as Target,
};

use super::files;
use super::usage::{StorageUsage, log_date};
use crate::maintenance::{Execution, MaintenanceTargets, Progress};

#[derive(Default)]
struct Removed {
    freed_bytes: u64,
    removed_items: u64,
    skipped: u64,
    note: Option<String>,
}

#[derive(Clone)]
pub struct StorageCleanup {
    usage: StorageUsage,
}

fn file_name(entry: &std::fs::DirEntry) -> String {
    entry.file_name().to_string_lossy().into_owned()
}

fn prune_logs(directory: &Path, older_than_days: u64, execution: &Execution) -> Removed {
    let age = Duration::from_secs(older_than_days * 86_400);
    let cutoff = SystemTime::now()
        .checked_sub(age)
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .and_then(|at| date::to_iso_string(at.as_millis() as i64))
        .unwrap_or_default();
    let cutoff = cutoff.get(..10).unwrap_or_default();
    let mut removed = Removed::default();
    for entry in files::entries(directory) {
        if execution.cancelled() {
            break;
        }
        if !log_date(&file_name(&entry)).is_some_and(|date| date < cutoff) {
            continue;
        }
        let bytes = files::file_size(&entry.path()).unwrap_or(0);
        match std::fs::remove_file(entry.path()) {
            Ok(()) => {
                removed.freed_bytes += bytes;
                removed.removed_items += 1;
            }
            Err(_) => removed.skipped += 1,
        }
    }
    removed
}

fn remove_file(path: &Path) -> io::Result<Removed> {
    let Some(bytes) = files::file_size(path) else {
        return Ok(Removed::default());
    };
    std::fs::remove_file(path)?;
    Ok(Removed {
        freed_bytes: bytes,
        removed_items: 1,
        ..Default::default()
    })
}

fn clear_directory(path: &Path, keep_root: bool, execution: &Execution) -> io::Result<Removed> {
    let mut removed = Removed::default();
    for entry in files::entries(path) {
        if execution.cancelled() {
            break;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() {
            removed.skipped += 1;
            continue;
        }
        let child = entry.path();
        let (bytes, result) = if kind.is_dir() {
            (
                files::size_of(&child).bytes,
                std::fs::remove_dir_all(&child),
            )
        } else {
            (
                files::file_size(&child).unwrap_or(0),
                std::fs::remove_file(&child),
            )
        };
        match result {
            Err(error) if error.kind() != io::ErrorKind::NotFound => removed.skipped += 1,
            _ => {
                removed.freed_bytes += bytes;
                removed.removed_items += 1;
            }
        }
    }
    if !keep_root && let Err(error) = std::fs::remove_dir(path) {
        let expected = matches!(
            error.kind(),
            io::ErrorKind::NotFound
                | io::ErrorKind::DirectoryNotEmpty
                | io::ErrorKind::AlreadyExists
        );
        if !expected {
            return Err(error);
        }
    }
    Ok(removed)
}

/// File work of one target, off the async threads.
async fn blocking(
    work: impl FnOnce() -> io::Result<Removed> + Send + 'static,
) -> Result<Removed, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

impl StorageCleanup {
    pub fn new(usage: StorageUsage) -> Self {
        Self { usage }
    }

    async fn conversations(
        &self,
        older_than_days: u64,
        targets: &dyn MaintenanceTargets,
        execution: &Execution,
    ) -> Result<Removed, String> {
        let directory = self.usage.paths().conversations.clone();
        let size = |directory: PathBuf| async move {
            tokio::task::spawn_blocking(move || files::size_of(&directory).bytes)
                .await
                .map_err(|error| error.to_string())
        };
        let before = size(directory.clone()).await?;
        let outcome = targets
            .prune_conversations(
                None,
                PruneProjectConversationsRequest::OlderThanDays { older_than_days },
                execution,
            )
            .await?;
        let after = size(directory).await?;
        Ok(Removed {
            freed_bytes: before.saturating_sub(after),
            removed_items: outcome.removed_conversation_count,
            skipped: outcome.skipped_count,
            note: (outcome.skipped_count > 0)
                .then(|| format!("{} active conversations were kept.", outcome.skipped_count)),
        })
    }

    async fn run(
        &self,
        target: Target,
        request: &StorageCleanupRequest,
        targets: &dyn MaintenanceTargets,
        execution: &Execution,
    ) -> Result<Removed, String> {
        let paths = self.usage.paths();
        let owned = execution.clone();
        match target {
            Target::Conversations => {
                let days = request.conversations_older_than_days.unwrap_or_default();
                self.conversations(days, targets, execution).await
            }
            Target::DatedLogs => {
                let (logs, days) = (
                    paths.logs.clone(),
                    request.logs_older_than_days.unwrap_or_default(),
                );
                blocking(move || Ok(prune_logs(&logs, days, &owned))).await
            }
            Target::RotatedEventLog => {
                let path = paths.logs.join("events.jsonl.1");
                blocking(move || remove_file(&path)).await
            }
            Target::CrashReports => {
                let path = paths.crashes.clone();
                blocking(move || clear_directory(&path, false, &owned)).await
            }
            Target::Cache => {
                let path = paths.cache.clone();
                blocking(move || clear_directory(&path, true, &owned)).await
            }
            Target::Tmp => {
                let path = paths.tmp.clone();
                blocking(move || clear_directory(&path, false, &owned)).await
            }
        }
    }

    pub async fn execute(
        &self,
        request: StorageCleanupRequest,
        targets: &dyn MaintenanceTargets,
        execution: &Execution,
    ) {
        let asked = [
            (
                request.conversations_older_than_days.is_some(),
                Target::Conversations,
                "Removing old inactive conversations…",
            ),
            (
                request.logs_older_than_days.is_some(),
                Target::DatedLogs,
                "Removing old dated logs…",
            ),
            (
                request.truncate_event_log == Some(true),
                Target::RotatedEventLog,
                "Removing the rotated event log…",
            ),
            (
                request.clear_crash_reports == Some(true),
                Target::CrashReports,
                "Clearing crash reports…",
            ),
            (
                request.clear_cache == Some(true),
                Target::Cache,
                "Clearing cached data…",
            ),
            (
                request.clear_tmp == Some(true),
                Target::Tmp,
                "Clearing temporary files…",
            ),
        ];
        let plans: Vec<_> = asked.into_iter().filter(|plan| plan.0).collect();
        execution.report(Progress {
            total_targets: Some(plans.len() as u64),
            ..Default::default()
        });
        let mut results: Vec<StorageCleanupResultType> = Vec::new();
        let mut freed_bytes = 0;
        for (_, target, message) in plans {
            let result = |outcome, removed: Removed, error| StorageCleanupResultType {
                target,
                outcome,
                freed_bytes: removed.freed_bytes,
                removed_items: removed.removed_items,
                skipped: removed.skipped,
                note: removed.note,
                error,
            };
            if execution.cancelled() {
                let removed = Removed {
                    note: Some("Stopped before this target started.".to_owned()),
                    ..Default::default()
                };
                results.push(result(Outcome::Cancelled, removed, None));
                continue;
            }
            execution.report(Progress {
                phase: Some(target.as_str().to_owned()),
                message: Some(message.to_owned()),
                current_target: Some(Some(target)),
                cancellable: Some(true),
                ..Default::default()
            });
            let done = match self.run(target, &request, targets, execution).await {
                Ok(removed) => {
                    let outcome = if execution.cancelled() {
                        Outcome::Cancelled
                    } else {
                        Outcome::Succeeded
                    };
                    result(outcome, removed, None)
                }
                Err(error) => {
                    let removed = Removed {
                        skipped: 1,
                        ..Default::default()
                    };
                    result(Outcome::Failed, removed, Some(error))
                }
            };
            freed_bytes += done.freed_bytes;
            results.push(done);
            self.usage.invalidate();
            let warnings = results
                .iter()
                .filter_map(|done| {
                    done.error.clone().or_else(|| {
                        (done.skipped > 0).then(|| {
                            done.note.clone().unwrap_or_else(|| {
                                let target = done.target.as_str();
                                format!("{} {target} items were skipped.", done.skipped)
                            })
                        })
                    })
                })
                .collect();
            execution.report(Progress {
                completed_targets: Some(results.len() as u64),
                freed_bytes: Some(freed_bytes),
                current_target: Some(None),
                current_item: Some(None),
                cancellable: Some(true),
                result: Some(MaintenanceResult::StorageCleanup {
                    targets: results.clone(),
                }),
                warnings: Some(warnings),
                ..Default::default()
            });
        }
        execution.report(Progress {
            phase: Some("finalizing".to_owned()),
            message: Some("Finalizing cleanup…".to_owned()),
            result: Some(MaintenanceResult::StorageCleanup { targets: results }),
            current_target: Some(None),
            ..Default::default()
        });
        self.usage.invalidate();
    }
}
