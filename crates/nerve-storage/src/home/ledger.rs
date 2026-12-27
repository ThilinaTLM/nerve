//! The home ledger: which released steps a home has, and which are pending. Rust only
//! plans; the steps run in the frozen migrator.

use std::fs;
use std::io;
use std::sync::LazyLock;

use serde::Deserialize;

use super::{AdmissionKind, Manifest};
use crate::StorageError;
use crate::paths::HomePaths;

#[derive(Debug, Clone, Deserialize)]
pub struct StepId {
    pub id: String,
}

/// One entry of `crates/nerve-storage/migrator/migrations.lock.json`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleasedStep {
    pub step: StepId,
    pub checksum: String,
    #[serde(default)]
    pub previous_checksums: Vec<String>,
    pub stage: String,
    #[serde(default)]
    pub rerun_on_change: bool,
}

impl ReleasedStep {
    fn knows(&self, checksum: &str) -> bool {
        self.checksum == checksum || self.previous_checksums.iter().any(|old| old == checksum)
    }
}

/// The steps the bundle holds, in order.
pub fn released_steps() -> &'static [ReleasedStep] {
    static STEPS: LazyLock<Vec<ReleasedStep>> = LazyLock::new(|| {
        serde_json::from_str(include_str!(
            "../../../../crates/nerve-storage/migrator/migrations.lock.json"
        ))
        .expect("the committed migrator lock is valid; a test reads it")
    });
    &STEPS
}

/// `None` when there is no manifest.
pub fn read_manifest(paths: &HomePaths) -> Result<Option<Manifest>, StorageError> {
    let refused = |reason: &str| StorageError::HomeUnsupported {
        kind: AdmissionKind::ManifestInvalid,
        reason: reason.to_owned(),
    };
    let bytes = match fs::read(&paths.manifest) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(refused("The home manifest could not be read.")),
    };
    serde_json::from_str(&nerve_compat::text::decode_utf8(&bytes))
        .ok()
        .and_then(|value| Manifest::parse(&value))
        .map(Some)
        .ok_or_else(|| refused("The home manifest is invalid; supported versions are 1 and 2."))
}

/// The steps still to run for a manifest that has a ledger. An unknown or out-of-order id
/// refuses the home, so old code never runs on converted data.
pub fn plan<'a>(
    manifest: &Manifest,
    steps: &'a [ReleasedStep],
) -> Result<Vec<&'a ReleasedStep>, StorageError> {
    let ledger = manifest.migrations.as_deref().unwrap_or_default();
    let refused = |reason: String| StorageError::HomeUnsupported {
        kind: AdmissionKind::LedgerUnexpected,
        reason,
    };
    let mut pending = Vec::new();
    for (index, applied) in ledger.iter().enumerate() {
        let Some(step) = steps.get(index).filter(|step| step.step.id == applied.id) else {
            return Err(refused(format!(
                "Unknown or out-of-order migration ledger ID: {}",
                applied.id
            )));
        };
        if step.knows(&applied.checksum) {
            continue;
        }
        if step.stage == "released" {
            return Err(refused(format!(
                "Released migration checksum mismatch: {}",
                applied.id
            )));
        }
        if step.rerun_on_change {
            pending.push(step);
        }
    }
    pending.extend(steps.iter().skip(ledger.len()));
    Ok(pending)
}

#[cfg(test)]
#[path = "tests/ledger.rs"]
mod tests;
