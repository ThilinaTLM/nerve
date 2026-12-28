//! Applies `files.edit` and `artifacts.edit` edits to files on disk: every file is read
//! and every edit resolved before anything is written, so a mismatch changes nothing; a
//! failed write restores the files already written.

use super::text_edits::{ParsedEdit, apply_edit, normalize};
use super::{RuntimeServices, artifacts, conflict, failed, invalid, io_failed, not_found};
use crate::quick::limits::{SCRIPT_EDIT_DIFF_BYTES, SCRIPT_EDIT_MAX_BYTES, SCRIPT_EDIT_MAX_FILES};
use crate::quick::{EditDetail, RunEnv, SdkError};
use nerve_compat::number::format_byte_size;
use nerve_contracts::QuickScriptHostCallEdit;
use nerve_tools::ToolError;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio_util::sync::CancellationToken;

/// Files a count mismatch names with their matches.
const MAX_FILES_NAMED: usize = 10;
const BOM: char = '\u{feff}';

#[derive(Clone)]
pub(super) struct EditFile {
    /// Absolute path.
    pub path: PathBuf,
    /// How messages and results name it: a workspace path or an artifact handle.
    pub shown: String,
}

pub(super) struct Planned {
    pub parsed: ParsedEdit,
    pub files: Vec<EditFile>,
    /// Expanded from a glob: a file without a match is skipped; the total must match.
    pub glob: Option<String>,
    /// [`file_version`] of the content the edit was computed from.
    pub version: Option<String>,
}

/// Identifies a file's content between the two calls of a `transform` edit.
pub(super) fn file_version(raw: &str) -> String {
    Sha256::digest(raw.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(super) fn dry_run(options: &Map<String, Value>) -> Result<bool, SdkError> {
    match options.get("dryRun") {
        None => Ok(false),
        Some(Value::Bool(dry_run)) => Ok(*dry_run),
        Some(_) => Err(invalid("dryRun must be a boolean.")),
    }
}

struct Loaded {
    file: EditFile,
    raw: String,
    bom: bool,
    crlf: bool,
    before: String,
    after: String,
    edits: Vec<(usize, u64)>,
}

impl Loaded {
    fn changed(&self) -> bool {
        self.after != self.before
    }

    /// The new content as written: with the BOM and line endings of the old.
    fn content(&self) -> String {
        let body = if self.crlf {
            self.after.replace('\n', "\r\n")
        } else {
            self.after.clone()
        };
        if self.bom {
            format!("{BOM}{body}")
        } else {
            body
        }
    }
}

pub(super) struct FileResult {
    pub path: String,
    pub changed: bool,
    pub added: u64,
    pub removed: u64,
    pub edits: Vec<(usize, u64)>,
}

pub(super) struct Outcome {
    pub files: Vec<FileResult>,
    /// Per changed file: `--- path` / `+++ path` and the hunks.
    pub diff: String,
    /// Files written with their new content.
    pub written: Vec<(EditFile, Vec<u8>)>,
}

/// Whether CRLF is the more frequent line ending.
fn mostly_crlf(body: &str) -> bool {
    let crlf = body.matches("\r\n").count();
    crlf > body.matches('\n').count() - crlf
}

fn load(planned: &[Planned], not_found_hint: &str) -> Result<Vec<Loaded>, SdkError> {
    let mut seen = HashSet::new();
    let files: Vec<&EditFile> = planned
        .iter()
        .flat_map(|edit| &edit.files)
        .filter(|file| seen.insert(&file.path))
        .collect();
    if files.len() > SCRIPT_EDIT_MAX_FILES {
        return Err(failed(format!(
            "the edits touch {} files; the limit is {SCRIPT_EDIT_MAX_FILES} per call. Split them over several files.edit calls.",
            files.len()
        )));
    }
    let mut loaded = Vec::new();
    let mut total = 0;
    for file in files {
        let info = match std::fs::metadata(&file.path) {
            Ok(info) => info,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Err(not_found(format!(
                    "file not found: {}. {not_found_hint}",
                    file.shown
                )));
            }
            Err(error) => return Err(io_failed(&error, &file.shown)),
        };
        if !info.is_file() {
            return Err(failed(format!("{} is not a regular file.", file.shown)));
        }
        total += info.len();
        if total > SCRIPT_EDIT_MAX_BYTES as u64 {
            return Err(failed(format!(
                "the edited files exceed {} per call. Split them over several files.edit calls.",
                format_byte_size(SCRIPT_EDIT_MAX_BYTES as u64)
            )));
        }
        let bytes = std::fs::read(&file.path).map_err(|error| io_failed(&error, &file.shown))?;
        let raw = String::from_utf8_lossy(&bytes).into_owned();
        if raw.contains('\0') {
            return Err(failed(format!(
                "{} appears to be a binary file.",
                file.shown
            )));
        }
        let body = raw.strip_prefix(BOM);
        let bom = body.is_some();
        let body = body.unwrap_or(&raw);
        let before = normalize(body);
        let crlf = mostly_crlf(body);
        loaded.push(Loaded {
            file: file.clone(),
            bom,
            crlf,
            after: before.clone(),
            before,
            raw,
            edits: Vec::new(),
        });
    }
    Ok(loaded)
}

/// Reads the files and applies every edit in memory.
fn resolve(planned: &[Planned], not_found_hint: &str) -> Result<Vec<Loaded>, SdkError> {
    let mut loaded = load(planned, not_found_hint)?;
    let by_path: HashMap<PathBuf, usize> = loaded
        .iter()
        .enumerate()
        .map(|(at, entry)| (entry.file.path.clone(), at))
        .collect();
    for edit in planned {
        let mut matched = 0;
        let mut places = Vec::new();
        for file in &edit.files {
            let entry = &mut loaded[by_path[&file.path]];
            if edit
                .version
                .as_ref()
                .is_some_and(|version| *version != file_version(&entry.raw))
            {
                return Err(conflict(format!(
                    "{} changed while transform ran; nothing was written. Run the edit again.",
                    file.shown
                )));
            }
            let (text, matches) =
                apply_edit(&entry.after, &edit.parsed, &file.shown, edit.glob.is_some())?;
            entry.after = text;
            matched += matches;
            if matches > 0 {
                places.push(format!("{} {matches}", file.shown));
            }
            if matches > 0 || edit.glob.is_none() {
                entry.edits.push((edit.parsed.index, matches));
            }
        }
        let Some(glob) = &edit.glob else { continue };
        let index = edit.parsed.index;
        let quoted = Value::from(glob.as_str());
        if matched == 0 {
            return Err(failed(format!(
                "edits[{index}] matched nothing in the {} files of glob {quoted}.",
                edit.files.len()
            )));
        }
        if let Some(count) = edit.parsed.count.filter(|count| *count != matched) {
            // Where the matches are, so the count or the pattern can be corrected.
            let more = match places.len().checked_sub(MAX_FILES_NAMED) {
                Some(more) if more > 0 => format!(", +{more} more files"),
                _ => String::new(),
            };
            places.truncate(MAX_FILES_NAMED);
            return Err(failed(format!(
                "edits[{index}] matched {matched} times across glob {quoted} ({}{more}); count is {count}.",
                places.join(", ")
            )));
        }
    }
    Ok(loaded)
}

/// Replaces the file through a temporary file and a rename, keeping symlinks and mode.
fn write_atomically(path: &Path, content: &[u8]) -> std::io::Result<()> {
    let target = nerve_compat::path::realpath(path).unwrap_or_else(|_| path.to_path_buf());
    let permissions = std::fs::metadata(&target).map(|info| info.permissions());
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    let mut temp = target.clone().into_os_string();
    temp.push(format!(".{}.{millis}.tmp", std::process::id()));
    let temp = PathBuf::from(temp);
    let outcome = std::fs::write(&temp, content)
        .and_then(|()| match permissions {
            Ok(permissions) => std::fs::set_permissions(&temp, permissions),
            Err(_) => Ok(()),
        })
        .and_then(|()| nerve_tools::exec::replace_file(&temp, &target));
    if outcome.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    outcome
}

fn tool_failed(error: ToolError) -> SdkError {
    failed(error.to_string())
}

// The queue's error type is `nerve-tools`'.
#[allow(clippy::result_large_err)]
pub(super) async fn apply(
    services: &Arc<RuntimeServices>,
    cancel: &CancellationToken,
    planned: Vec<Planned>,
    dry_run: bool,
    not_found_hint: &'static str,
) -> Result<Outcome, SdkError> {
    let loaded = tokio::task::spawn_blocking(move || resolve(&planned, not_found_hint))
        .await
        .map_err(|error| failed(error.to_string()))??;
    let touched: Vec<Loaded> = loaded.into_iter().filter(|e| !e.edits.is_empty()).collect();
    let mut written: Vec<(EditFile, Vec<u8>)> = Vec::new();
    let mut originals = Vec::new();
    if !dry_run {
        for entry in touched.iter().filter(|e| e.changed()) {
            let content = entry.content().into_bytes();
            let (path, raw, shown) = (
                entry.file.path.clone(),
                entry.raw.clone(),
                entry.file.shown.clone(),
            );
            let bytes = content.clone();
            let outcome = services
                .files
                .run(&entry.file.path, cancel, move || {
                    let current = std::fs::read(&path).ok();
                    if current.is_none_or(|c| String::from_utf8_lossy(&c) != raw.as_str()) {
                        return Ok(Some(format!(
                            "{shown} changed while the edits were prepared; nothing was written. Read it again and retry."
                        )));
                    }
                    write_atomically(&path, &bytes)
                        .map_err(|error| ToolError::message(error.to_string()))?;
                    Ok(None)
                })
                .await;
            let error = match outcome {
                Ok(None) => {
                    written.push((entry.file.clone(), content));
                    originals.push(entry.raw.clone());
                    continue;
                }
                Ok(Some(changed)) => conflict(changed),
                Err(error) => tool_failed(error),
            };
            for ((file, _), raw) in written.iter().zip(originals) {
                let path = file.path.clone();
                let restore = CancellationToken::new();
                let _ = services
                    .files
                    .run(&file.path, &restore, move || {
                        write_atomically(&path, raw.as_bytes())
                            .map_err(|error| ToolError::message(error.to_string()))
                    })
                    .await;
            }
            return Err(error);
        }
    }

    let libraries = services.libraries.clone();
    tokio::task::spawn_blocking(move || {
        let mut diffs = Vec::new();
        let mut files = Vec::new();
        for entry in &touched {
            let diff = if entry.changed() {
                libraries
                    .diff(&entry.before, &entry.after)
                    .map_err(|error| failed(error.to_string()))?
            } else {
                String::new()
            };
            let lines = |sign| diff.split('\n').filter(|l| l.starts_with(sign)).count() as u64;
            files.push(FileResult {
                path: entry.file.shown.clone(),
                changed: entry.changed(),
                added: lines('+'),
                removed: lines('-'),
                edits: entry.edits.clone(),
            });
            if entry.changed() {
                let shown = &entry.file.shown;
                diffs.push(format!("--- {shown}\n+++ {shown}\n{diff}"));
            }
        }
        Ok(Outcome {
            files,
            diff: diffs.join("\n"),
            written,
        })
    })
    .await
    .map_err(|error| failed(error.to_string()))?
}

/// `[0] 6 in 3 files, [1] 1 in 1 file`: each edit's matches over the files it touched.
fn match_summary(files: &[FileResult]) -> String {
    let mut totals: BTreeMap<usize, (u64, u64)> = BTreeMap::new();
    for &(index, matches) in files.iter().flat_map(|file| &file.edits) {
        let total = totals.entry(index).or_default();
        total.0 += matches;
        total.1 += u64::from(matches > 0);
    }
    totals
        .iter()
        .map(|(index, (matches, files))| {
            let plural = if *files == 1 { "" } else { "s" };
            format!("[{index}] {matches} in {files} file{plural}")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// What both edit methods return: the diff is capped, the full one saved as an artifact.
/// The run's result names each edit's match count, and the call's record gets the diff.
pub(super) async fn result(
    env: &RunEnv,
    outcome: Outcome,
    dry_run: bool,
    // `transform` edits have no match counts to report.
    counted: bool,
    detail: &EditDetail,
) -> Result<Value, SdkError> {
    let mut diff_file = None;
    let diff = if outcome.diff.len() <= SCRIPT_EDIT_DIFF_BYTES {
        outcome.diff.clone()
    } else {
        let head = String::from_utf8_lossy(&outcome.diff.as_bytes()[..SCRIPT_EDIT_DIFF_BYTES]);
        let shown = head.strip_suffix('\u{fffd}').unwrap_or(&head);
        let saved = async {
            let name = artifacts::fresh_name(env, "edit", ".diff").await?;
            artifacts::write(env, &name, outcome.diff.as_bytes()).await
        }
        .await;
        match saved {
            Ok(handle) => {
                let diff = format!("{shown}\n[diff truncated; full diff: {handle}]");
                diff_file = Some(handle);
                diff
            }
            Err(_) => format!("{shown}\n[diff truncated]"),
        }
    };
    let changed: Vec<&FileResult> = outcome.files.iter().filter(|f| f.changed).collect();
    let summary = if counted {
        match_summary(&outcome.files)
    } else {
        let plural = if changed.len() == 1 { "" } else { "s" };
        format!("{} file{plural} changed", changed.len())
    };
    let note = format!(
        "{}{}: {summary}",
        if dry_run {
            "Dry run, nothing written. "
        } else {
            ""
        },
        if counted { "Edit matches" } else { "Transform" },
    );
    env.change(|changes| changes.notes.push(note));
    let _ = detail.set(QuickScriptHostCallEdit {
        files: changed.len() as u64,
        added: changed.iter().map(|f| f.added).sum(),
        removed: changed.iter().map(|f| f.removed).sum(),
        diff: diff.clone(),
        diff_file: diff_file.clone(),
        dry_run: dry_run.then_some(true),
    });
    let files: Vec<Value> = outcome
        .files
        .iter()
        .map(|file| {
            let edits: Vec<Value> = file
                .edits
                .iter()
                .map(|(index, matches)| json!({ "index": index, "matches": matches }))
                .collect();
            json!({
                "path": file.path,
                "changed": file.changed,
                "added": file.added,
                "removed": file.removed,
                "edits": edits,
            })
        })
        .collect();
    let mut value = json!({ "files": files });
    if dry_run {
        value["dryRun"] = true.into();
    }
    // Read and removed by the prelude: a transform's result prints without match counts.
    if !counted {
        value["counted"] = false.into();
    }
    value["diff"] = diff.into();
    if let Some(file) = diff_file {
        value["diffFile"] = file.into();
    }
    Ok(value)
}
