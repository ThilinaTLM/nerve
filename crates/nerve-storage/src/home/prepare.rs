//! Bringing a home to the current layout: the fresh manifest, the frozen migrator and the
//! directories.

use std::fs;
use std::path::Path;

use tokio_util::sync::CancellationToken;

use super::{AdmissionKind, HomeClass, LedgerEntry, Manifest, inspect_home, is_fresh_home};
use super::{HomeInspection, plan, read_manifest, released_steps};
use crate::StorageError;
use crate::files;
use crate::lock::HomeLock;
use crate::migrator::{MigrationProgress, Migrator, Operation};
use crate::paths::HomePaths;

/// The directories of a home and their modes, repaired at every start.
const DIRECTORIES: [(&str, u32); 13] = [
    ("config", 0o755),
    ("secrets", 0o700),
    ("data", 0o700),
    ("data/conversations", 0o700),
    ("data/images", 0o700),
    ("data/plans", 0o755),
    ("tls", 0o700),
    ("tmp", 0o700),
    ("cache", 0o700),
    ("logs", 0o700),
    ("crashes", 0o700),
    ("migrations", 0o700),
    ("backups", 0o700),
];

/// What a prepared home still needs from the server, under the same lock: revalidate
/// settings if `ran_steps`, load settings (create them if `unfinished`), then
/// `SecretStore::initialize_or_validate(unfinished)`. The database opens after that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    pub fresh: bool,
    /// The steps that ran now.
    pub ran_steps: Vec<String>,
    /// Fresh, or a first start that stopped before credentials and database existed.
    pub unfinished: bool,
}

/// The operations on one home that need its lock.
pub struct Home<'lock> {
    lock: &'lock HomeLock,
    paths: HomePaths,
}

impl<'lock> Home<'lock> {
    pub fn new(lock: &'lock HomeLock) -> Self {
        Home {
            lock,
            paths: HomePaths::new(lock.home()),
        }
    }

    /// The steps this home still has to run. Empty for a fresh home. A home without a
    /// ledger is admitted by the migrator, so all steps are listed.
    pub fn pending_steps(&self) -> Result<Vec<String>, StorageError> {
        let ids =
            |steps: &[&super::ReleasedStep]| steps.iter().map(|s| s.step.id.clone()).collect();
        match read_manifest(&self.paths)? {
            Some(manifest) if manifest.migrations.is_some() => {
                Ok(ids(&plan(&manifest, released_steps())?))
            }
            Some(_) => Ok(ids(&released_steps().iter().collect::<Vec<_>>())),
            None => {
                self.require_fresh()?;
                Ok(Vec::new())
            }
        }
    }

    /// Writes the manifest of a fresh home, runs pending steps, and creates the
    /// directories. A current home starts no Node process.
    pub async fn prepare(
        &self,
        home_class: HomeClass,
        migrator: &Migrator,
        progress: impl FnMut(MigrationProgress) + Send,
        cancel: &CancellationToken,
    ) -> Result<Prepared, StorageError> {
        let manifest = read_manifest(&self.paths)?;
        let fresh = manifest.is_none();
        let pending = self.pending_steps()?;
        if fresh {
            self.write_fresh_manifest(home_class).await?;
        }
        if pending.is_empty() {
            self.recover_cleanup()?;
        } else {
            migrator
                .run(self.lock, Operation::Migrate, progress, cancel)
                .await?;
        }
        files::ensure_dir(self.lock.home(), 0o700)?;
        for (directory, mode) in DIRECTORIES {
            files::ensure_dir(&self.lock.home().join(directory), mode)?;
        }
        let unfinished = fresh
            || (!files::path_exists(&self.paths.credentials)?
                && !files::path_exists(&self.paths.sqlite)?);
        Ok(Prepared {
            fresh,
            ran_steps: pending,
            unfinished,
        })
    }

    /// What an upgrade would do, without writing. Only the migrator can admit a home
    /// that has no ledger yet, so it is asked for a dry run.
    pub(crate) async fn plan_offline(
        &self,
        migrator: &Migrator,
        cancel: &CancellationToken,
    ) -> Result<Prepared, StorageError> {
        let manifest = read_manifest(&self.paths)?;
        let fresh = manifest.is_none();
        let ran_steps = self.pending_steps()?;
        if manifest.is_some_and(|manifest| manifest.migrations.is_none()) {
            migrator
                .run(self.lock, Operation::Plan, |_| {}, cancel)
                .await?;
        }
        Ok(Prepared {
            fresh,
            ran_steps,
            unfinished: fresh,
        })
    }

    /// The pending steps and nothing else.
    pub(crate) async fn upgrade(
        &self,
        migrator: &Migrator,
        progress: impl FnMut(MigrationProgress) + Send,
        cancel: &CancellationToken,
    ) -> Result<(), StorageError> {
        if read_manifest(&self.paths)?.is_some() && self.pending_steps().is_ok_and(|s| s.is_empty())
        {
            return self.recover_cleanup();
        }
        migrator
            .run(self.lock, Operation::Migrate, progress, cancel)
            .await
    }

    /// Records that the user gives up `ids` of the last failure. The next run skips them.
    pub async fn discard_failed(
        &self,
        ids: &[String],
        migrator: &Migrator,
        cancel: &CancellationToken,
    ) -> Result<(), StorageError> {
        migrator
            .run(self.lock, Operation::Discard(ids), |_| {}, cancel)
            .await
    }

    /// Restores the home to what it was before the failed step.
    pub async fn rollback(
        &self,
        migrator: &Migrator,
        cancel: &CancellationToken,
    ) -> Result<(), StorageError> {
        migrator
            .run(self.lock, Operation::Rollback, |_| {}, cancel)
            .await
    }

    fn require_fresh(&self) -> Result<(), StorageError> {
        let home = self.lock.home();
        if is_fresh_home(home)? {
            return Ok(());
        }
        let reason = match inspect_home(home)? {
            HomeInspection::Unsupported { reason, .. } => reason,
            _ => "The home layout is unrecognized.".to_owned(),
        };
        Err(StorageError::HomeUnsupported {
            kind: AdmissionKind::LayoutUnrecognized,
            reason,
        })
    }

    /// Nothing to convert: a fresh home starts with every released step recorded.
    async fn write_fresh_manifest(&self, home_class: HomeClass) -> Result<(), StorageError> {
        let applied_at = crate::time::now_iso();
        let ledger = released_steps()
            .iter()
            .map(|step| LedgerEntry {
                id: step.step.id.clone(),
                checksum: step.checksum.clone(),
                applied_at: applied_at.clone(),
            })
            .collect();
        files::create_directories(self.lock.home(), None)?;
        let manifest = Manifest::current(home_class, ledger);
        files::atomic_write_json(&self.paths.manifest, &manifest, Some(0o600)).await?;
        Ok(())
    }

    /// A crash after the last ledger entry leaves work folders behind. Homes without the
    /// marker are never scanned.
    fn recover_cleanup(&self) -> Result<(), StorageError> {
        let work = &self.paths.migration_work;
        let marker = work.join("cleanup-needed.json");
        if !files::path_exists(&marker)? {
            return Ok(());
        }
        let manifest = read_manifest(&self.paths)?;
        for applied in manifest
            .iter()
            .filter_map(|m| m.migrations.as_ref())
            .flatten()
        {
            remove_tree(&work.join(&applied.id))?;
        }
        remove_file(&work.join("manifest.before.json"))?;
        remove_file(&self.paths.migration_failure_report)?;
        remove_file(&marker)?;
        Ok(())
    }
}

fn remove_file(path: &Path) -> std::io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn remove_tree(path: &Path) -> std::io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "tests/prepare.rs"]
mod tests;
