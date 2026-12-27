//! What the migrator leaves behind, and what a storage failure means to the user.

use nerve_compat::json::WholeNumber as _;
use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::StorageError;
use crate::files::{self, WriteOptions};
use crate::paths::HomePaths;

/// One unit a step could not convert; the user may give it up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Discardable {
    /// `conversation` or `configuration`.
    pub kind: String,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub reason: String,
}

/// `migrations/last-failure.json`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureReport {
    pub step: Option<String>,
    pub phase: String,
    pub error: String,
    pub failed_at: String,
    #[serde(default)]
    pub discardable: Vec<Discardable>,
    #[serde(default)]
    pub rollback_available: bool,
}

/// The `failure` of the server lifecycle.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LifecycleFailure {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report_path: Option<String>,
    pub retryable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discardable: Option<Vec<Discardable>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rollback_available: Option<bool>,
}

/// The last failed upgrade, if its report can be read.
pub fn failure_report(home: &Path) -> Option<FailureReport> {
    let bytes = fs::read(HomePaths::new(home).migration_failure_report).ok()?;
    serde_json::from_value(
        nerve_compat::json::parse(&nerve_compat::text::decode_utf8(&bytes)).ok()?,
    )
    .ok()
}

/// How a failure of the storage phase is shown. A report of an earlier attempt is used
/// also for an unrelated error, as released servers do.
pub fn classify_failure(error: &StorageError, home: &Path) -> LifecycleFailure {
    let message = error.to_string();
    let plain = |code: &str, retryable| LifecycleFailure {
        code: code.to_owned(),
        message: message.clone(),
        step: None,
        phase: None,
        report_path: None,
        retryable,
        discardable: None,
        rollback_available: None,
    };
    match error {
        StorageError::TokenMissing | StorageError::TokenEmpty(_) => {
            return plain(error.code(), false);
        }
        _ => {}
    }
    // The admission kind also crosses the migrator boundary inside the message.
    if message.contains("[NERVE_HOME_ADMISSION:") {
        return plain("HOME_UNSUPPORTED", false);
    }
    let Some(report) = failure_report(home) else {
        return plain("STORAGE_FAILED", true);
    };
    let path = HomePaths::new(home).migration_failure_report;
    LifecycleFailure {
        step: report.step,
        phase: Some(report.phase),
        report_path: Some(path.to_string_lossy().into_owned()),
        discardable: (!report.discardable.is_empty()).then_some(report.discardable),
        rollback_available: Some(report.rollback_available),
        ..plain("MIGRATION_FAILED", true)
    }
}

/// Is `step` an upgrade step id, `NNNN-name`?
pub fn is_step_id(step: &str) -> bool {
    step.split_once('-').is_some_and(|(number, name)| {
        number.len() == 4
            && number.bytes().all(|b| b.is_ascii_digit())
            && !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

/// The reports nobody dismissed, in step order. A damaged report never affects the
/// workbench, so it is skipped. The caller decodes and validates each.
pub fn unseen_upgrade_reports(home: &Path) -> Vec<Value> {
    let directory = HomePaths::new(home).migration_reports;
    let Ok(entries) = fs::read_dir(&directory) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .collect();
    names.sort();
    names
        .iter()
        .filter_map(|name| {
            let step = name.strip_suffix(".json").filter(|step| is_step_id(step))?;
            if names.binary_search(&format!("{step}.seen")).is_ok() {
                return None;
            }
            let bytes = fs::read(directory.join(name)).ok()?;
            let report: Value =
                nerve_compat::json::parse(&nerve_compat::text::decode_utf8(&bytes)).ok()?;
            (is_report(&report) && report["step"] == *step).then(|| known_fields(&report))
        })
        .collect()
}

/// What the released schema keeps of a report: the frozen steps also write fields it does
/// not name, such as `setAsideSummary`, and clients never saw them.
fn known_fields(report: &Value) -> Value {
    let pick = |value: &Value, keys: &[&str]| {
        let fields = keys
            .iter()
            .filter_map(|key| Some(((*key).to_owned(), value.get(key)?.clone())));
        Value::Object(fields.collect())
    };
    let mut known = pick(
        report,
        &["step", "description", "completedAt", "setAside", "losses"],
    );
    for (list, keys) in [
        (
            "setAside",
            &["kind", "id", "title", "reason", "quarantinePath"][..],
        ),
        ("losses", &["reason", "count"][..]),
    ] {
        if let Some(items) = known[list].as_array_mut() {
            items.iter_mut().for_each(|item| *item = pick(item, keys));
        }
    }
    known
}

/// The released `upgradeReportSchema`.
fn is_report(report: &Value) -> bool {
    let text = |value: &Value| value.is_string();
    let entries = |key: &str, valid: &dyn Fn(&Value) -> bool| {
        report[key]
            .as_array()
            .is_some_and(|items| items.iter().all(valid))
    };
    text(&report["description"])
        && text(&report["completedAt"])
        && entries("setAside", &|item| {
            matches!(
                item["kind"].as_str(),
                Some("conversation" | "configuration")
            ) && text(&item["id"])
                && item.get("title").is_none_or(text)
                && text(&item["reason"])
                && text(&item["quarantinePath"])
        })
        && entries("losses", &|item| {
            text(&item["reason"]) && item["count"].whole_u64().is_some()
        })
}

/// Marks a report as seen. `false` when the step id is invalid or has no report.
pub async fn dismiss_report(home: &Path, step: &str) -> io::Result<bool> {
    let directory = HomePaths::new(home).migration_reports;
    if !is_step_id(step) || !files::path_exists(&directory.join(format!("{step}.json")))? {
        return Ok(false);
    }
    let options = WriteOptions {
        mode: Some(0o600),
        ..WriteOptions::default()
    };
    files::atomic_write(&directory.join(format!("{step}.seen")), Vec::new(), options).await?;
    Ok(true)
}

#[cfg(test)]
#[path = "tests/reports.rs"]
mod tests;
