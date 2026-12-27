//! Upgrading a home while no server runs.

use std::path::Path;

use tokio_util::sync::CancellationToken;

use crate::StorageError;
use crate::home::{Home, HomeClass, Prepared};
use crate::lock::HomeLock;
use crate::migrator::{MigrationProgress, Migrator};
use crate::paths;

/// The outcome of an offline upgrade.
pub struct Offline {
    /// Still held: a fresh home needs its settings and secrets written under it.
    pub lock: HomeLock,
    /// The steps that ran, or on a dry run would run. A fresh home has `fresh` set.
    pub prepared: Prepared,
}

/// The work of `nerve-server migrate`. A dry run writes nothing. A plan that fails is
/// run for real too, so that the failure report is written.
pub async fn migrate_offline(
    home: &Path,
    migrator: &Migrator,
    dry_run: bool,
    progress: impl FnMut(MigrationProgress) + Send,
    cancel: &CancellationToken,
) -> Result<Offline, StorageError> {
    let home = paths::normalize(&std::path::absolute(home)?);
    if let Some(parent) = home.parent() {
        crate::files::create_directories(parent, None)?;
    }
    let lock = HomeLock::try_acquire(&home)?;
    let prepared = run(&lock, migrator, dry_run, progress, cancel).await?;
    Ok(Offline { lock, prepared })
}

async fn run(
    lock: &HomeLock,
    migrator: &Migrator,
    dry_run: bool,
    progress: impl FnMut(MigrationProgress) + Send,
    cancel: &CancellationToken,
) -> Result<Prepared, StorageError> {
    let operations = Home::new(lock);
    let plan = match operations.plan_offline(migrator, cancel).await {
        Ok(plan) => plan,
        Err(error) => {
            if !dry_run {
                // The migrator fails the same way and keeps the report.
                let _ = operations.upgrade(migrator, progress, cancel).await;
            }
            return Err(error);
        }
    };
    if dry_run {
        return Ok(plan);
    }
    if plan.fresh {
        operations
            .prepare(HomeClass::Standard, migrator, progress, cancel)
            .await
    } else {
        // Like the released command, only the steps: no directories are created.
        operations.upgrade(migrator, progress, cancel).await?;
        Ok(plan)
    }
}

#[cfg(test)]
#[path = "tests/offline.rs"]
mod tests;
