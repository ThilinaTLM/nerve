//! Edits Nerve makes on the user's behalf keep the approval of an approved file.

use std::path::{Path, PathBuf};

use nerve_contracts::{TrustedResourceKind, TrustedResourceStatus};
use serde_json::json;

use super::{
    TrustStore, bytes_digest, key, now_iso, parse_row, publish, readable, replace_row, update_row,
};
use crate::error::{ConfigError, Result};
use crate::store::TrustCommit as StoreCommit;

async fn read_optional(path: &Path) -> Result<Option<Vec<u8>>> {
    match tokio::fs::read(path).await {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Carries the approval over once the written file is confirmed to hold exactly the output.
pub struct TrustCommit {
    store: TrustStore,
    kind: TrustedResourceKind,
    project_id: Option<String>,
    path: PathBuf,
    before: Option<nerve_contracts::TrustedResource>,
}

impl TrustCommit {
    pub async fn commit(self, path: &Path, output: &[u8]) -> Result<()> {
        if path != self.path || read_optional(&self.path).await?.as_deref() != Some(output) {
            return Ok(());
        }
        let digest = bytes_digest(output);
        let (mirror, generation) = (self.store.mirror.clone(), self.store.generation.clone());
        let resource_key = super::resource_key(&self.path.to_string_lossy());
        let Self {
            kind,
            project_id,
            before,
            ..
        } = self;
        self.store
            .db
            .call(move |session| {
                session.transaction(|session| {
                    let key = key(kind, project_id.as_deref(), &resource_key);
                    // A decision made while the file was written stands.
                    if readable(session.conn(), &key)? != before {
                        return Ok(());
                    }
                    let now = now_iso();
                    let existed = before.is_some();
                    let row = match before {
                        Some(mut row) => {
                            row.content_digest = digest;
                            row.status = TrustedResourceStatus::Trusted;
                            row.updated_at = now;
                            row
                        }
                        None => parse_row(&json!({
                            "id": crate::ids::create_id("trust"),
                            "kind": kind,
                            "projectId": project_id,
                            "resourceKey": resource_key,
                            "name": null,
                            "contentDigest": digest,
                            "status": "trusted",
                            "grants": null,
                            "createdAt": now,
                            "updatedAt": now,
                        }))?,
                    };
                    if existed {
                        update_row(session.conn(), &row)?;
                    } else {
                        replace_row(session.conn(), &row)?;
                    }
                    publish(session, &mirror, &generation, key)
                })
            })
            .await
    }

    /// The shape a [`crate::store::ScopedStore`] takes.
    pub fn into_store_commit(self) -> StoreCommit {
        Box::new(move |path, output| Box::pin(async move { self.commit(&path, &output).await }))
    }
}

impl TrustStore {
    /// The one capture of an edit Nerve makes for the user; `project_id` `None` is the user's.
    /// There is a commit only when the edit may keep trust: `source` matches the approved
    /// digest, or Nerve creates the file (`source` is `None`) and the path was not declined.
    /// So `source` may be `None` only when the file is missing, and the output must be built
    /// from `source`, not from another read. A file that needs review or was declined stays so.
    pub fn capture(
        &self,
        kind: TrustedResourceKind,
        project_id: Option<&str>,
        path: &Path,
        source: Option<&[u8]>,
    ) -> Result<Option<TrustCommit>> {
        let before = self.find(kind, project_id, &path.to_string_lossy())?;
        let trusted = before
            .as_ref()
            .is_some_and(|row| row.status == TrustedResourceStatus::Trusted);
        match source {
            None if before.is_some() && !trusted => return Ok(None),
            Some(source)
                if !trusted
                    || before.as_ref().map(|row| row.content_digest.as_str())
                        != Some(&bytes_digest(source)) =>
            {
                return Ok(None);
            }
            _ => {}
        }
        Ok(Some(TrustCommit {
            store: self.clone(),
            kind,
            project_id: project_id.map(str::to_owned),
            path: path.to_path_buf(),
            before,
        }))
    }

    /// Runs a write of `path` that Nerve makes for the user: `write` gets the original bytes
    /// (`None` for a missing file) and returns the bytes it wrote, or `None` when it wrote
    /// nothing.
    pub async fn trusted_write<E: From<ConfigError>>(
        &self,
        kind: TrustedResourceKind,
        project_id: Option<&str>,
        path: &Path,
        write: impl AsyncFnOnce(Option<Vec<u8>>) -> std::result::Result<Option<Vec<u8>>, E>,
    ) -> std::result::Result<(), E> {
        let source = read_optional(path).await?;
        let commit = self.capture(kind, project_id, path, source.as_deref())?;
        let output = write(source).await?;
        if let (Some(commit), Some(output)) = (commit, output) {
            commit.commit(path, &output).await?;
        }
        Ok(())
    }
}
