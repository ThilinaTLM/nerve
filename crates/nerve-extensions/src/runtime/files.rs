//! `files.*`: the workspace's files, each call checked as the matching direct tool.

use super::edits::{self, EditFile, Planned};
use super::text_edits::{ParsedEdit, TextEdit, normalize, parse_edit};
use super::{
    Call, artifacts, content_value, direct, failed, invalid, io_failed, not_found, payload_bytes,
    prepared, read_as, shown_path,
};
use crate::quick::limits::{SCRIPT_EDIT_MAX_BYTES, SCRIPT_EDIT_MAX_FILES};
use crate::quick::{NestedCheck, PreparedCall, RunEnv, SdkError};
use nerve_compat::json::WholeNumber as _;
use nerve_compat::number::format_byte_size;
use nerve_tools::exec::FileContext;
use nerve_tools::exec::path::{resolve, resolve_tool_path};
use serde_json::{Map, Value, json};
use std::path::PathBuf;
use std::sync::Arc;

// Both defaults equal the number of items a printed array shows, so a default call
// prints whole.
const LIST_LIMIT: u64 = 100;
const SEARCH_LIMIT: u64 = 100;
const MAX_LIMIT: u64 = 2000;
const ARTIFACT_PREFIX: &str = "artifact:";

struct Workspace {
    path: PathBuf,
    shown: String,
}

impl Workspace {
    fn path_arg(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }
}

fn workspace_path(value: Option<&Value>, label: &str, env: &RunEnv) -> Result<Workspace, SdkError> {
    let Some(value) = value
        .and_then(Value::as_str)
        .filter(|v| !nerve_compat::text::trim(v).is_empty())
    else {
        return Err(invalid(format!(
            "{label} must be a non-empty workspace path."
        )));
    };
    if value.starts_with(ARTIFACT_PREFIX) {
        return Err(invalid(format!(
            "{value} is an artifact; use artifacts.* for artifacts and files.* for workspace paths."
        )));
    }
    let path = resolve_tool_path(&env.host.cwd, value);
    let shown = shown_path(&env.host.cwd, &path);
    Ok(Workspace { path, shown })
}

fn limit_of(value: Option<&Value>, fallback: u64) -> Result<u64, SdkError> {
    match value {
        None => Ok(fallback),
        Some(value) => match value.as_f64() {
            Some(n) if n.fract() == 0.0 && n >= 1.0 => Ok((n as u64).min(MAX_LIMIT)),
            _ => Err(invalid("limit must be a positive integer.")),
        },
    }
}

fn optional_string(options: &Map<String, Value>, name: &str) -> Result<Option<String>, SdkError> {
    match options.get(name) {
        None => Ok(None),
        Some(Value::String(s)) if !nerve_compat::text::trim(s).is_empty() => Ok(Some(s.clone())),
        Some(_) => Err(invalid(format!("{name} must be a non-empty string."))),
    }
}

/// The options as tool arguments, without the absent ones.
fn arguments(entries: impl IntoIterator<Item = (&'static str, Option<Value>)>) -> Value {
    Value::Object(
        entries
            .into_iter()
            .filter_map(|(key, value)| Some((key.to_string(), value?)))
            .collect(),
    )
}

fn context(env: &RunEnv, call: &super::RuntimeServices) -> FileContext {
    FileContext {
        cwd: env.host.cwd.clone(),
        files: call.files.clone(),
        libraries: call.libraries.clone(),
        cancel: env.cancel.clone(),
    }
}

/// Where a search result's paths start.
fn result_root(result: &Value, env: &RunEnv) -> PathBuf {
    result["path"]
        .as_str()
        .map_or_else(|| env.host.cwd.clone(), PathBuf::from)
}

/// Workspace files matching a `find` pattern, relative to the cwd, and how many match.
async fn find_paths(
    context: &FileContext,
    env: &RunEnv,
    glob: &str,
    path: Option<&str>,
    limit: u64,
) -> Result<(Vec<String>, u64), SdkError> {
    let args = arguments([
        ("pattern", Some(glob.into())),
        ("path", path.map(Value::from)),
        ("limit", Some(limit.into())),
    ]);
    let found = nerve_tools::exec::search::find(context, &args)
        .await
        .map_err(|error| failed(error.to_string()))?;
    let found = serde_json::to_value(found).map_err(|error| failed(error.to_string()))?;
    let root = result_root(&found, env);
    let paths: Vec<String> = found["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry["path"].as_str())
        .map(|entry| shown_path(&env.host.cwd, &resolve(&root, entry)))
        .collect();
    let total = found["details"]["totalEntries"]
        .whole_u64()
        .unwrap_or(paths.len() as u64);
    Ok((paths, total))
}

fn limit_note(env: &RunEnv, method: &str, shown: usize, total: u64, limit: u64) {
    let shown = shown as u64;
    if shown < limit {
        return;
    }
    let of = if total > shown {
        format!(" of {total}")
    } else {
        String::new()
    };
    let note = format!(
        "{method}: showing the first {shown}{of}; narrow the query or raise limit (max {MAX_LIMIT})."
    );
    env.change(|changes| changes.notes.push(note));
}

pub(super) fn list(call: Call) -> Result<PreparedCall, SdkError> {
    let Some(glob) = optional_string(&call.options, "glob")? else {
        return Err(invalid("glob must be a non-empty string."));
    };
    let path = optional_string(&call.options, "path")?;
    let limit = limit_of(call.options.get("limit"), LIST_LIMIT)?;
    let summary = match &path {
        Some(path) => format!(
            "{glob} in {}",
            shown_path(
                &call.env.host.cwd,
                &resolve_tool_path(&call.env.host.cwd, path)
            )
        ),
        None => glob.clone(),
    };
    let args = arguments([
        ("pattern", Some(glob.clone().into())),
        ("path", path.clone().map(Value::from)),
    ]);
    let (env, services) = (call.env, call.services);
    Ok(prepared(
        vec![direct("find", args, summary.clone())],
        summary,
        Box::pin(async move {
            let context = context(&env, &services);
            let (paths, total) = find_paths(&context, &env, &glob, path.as_deref(), limit).await?;
            limit_note(&env, "files.list", paths.len(), total, limit);
            Ok(paths.into())
        }),
    ))
}

pub(super) fn search(call: Call) -> Result<PreparedCall, SdkError> {
    let Some(pattern) = optional_string(&call.options, "pattern")? else {
        return Err(invalid("pattern must be a non-empty string."));
    };
    for flag in ["literal", "ignoreCase"] {
        if call.options.get(flag).is_some_and(|v| !v.is_boolean()) {
            return Err(invalid(format!("{flag} must be a boolean.")));
        }
    }
    let flag = |name| call.options.get(name) == Some(&Value::Bool(true));
    let (literal, ignore_case) = (flag("literal"), flag("ignoreCase"));
    let glob = optional_string(&call.options, "glob")?;
    let path = optional_string(&call.options, "path")?;
    let limit = limit_of(call.options.get("limit"), SEARCH_LIMIT)?;
    let check = direct(
        "grep",
        arguments([
            ("pattern", Some(pattern.clone().into())),
            ("glob", glob.clone().map(Value::from)),
            ("path", path.clone().map(Value::from)),
        ]),
        pattern.clone(),
    );
    let args = arguments([
        ("pattern", Some(pattern.clone().into())),
        ("literal", Some(literal.into())),
        ("ignoreCase", Some(ignore_case.into())),
        ("limit", Some(limit.into())),
        ("glob", glob.map(Value::from)),
        ("path", path.map(Value::from)),
    ]);
    let (env, services) = (call.env, call.services);
    Ok(prepared(
        vec![check],
        pattern,
        Box::pin(async move {
            let context = context(&env, &services);
            let found = nerve_tools::exec::search::grep(&context, &args)
                .await
                .map_err(|error| failed(error.to_string()))?;
            let found = serde_json::to_value(found).map_err(|error| failed(error.to_string()))?;
            let root = result_root(&found, &env);
            let matches: Vec<Value> = found["matches"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|entry| {
                    let path = resolve(&root, entry["path"].as_str().unwrap_or_default());
                    json!({
                        "path": shown_path(&env.host.cwd, &path),
                        "line": entry["line"],
                        "text": entry["text"],
                    })
                })
                .collect();
            let total = found["details"]["totalMatches"]
                .whole_u64()
                .unwrap_or(matches.len() as u64);
            limit_note(&env, "files.search", matches.len(), total, limit);
            Ok(matches.into())
        }),
    ))
}

async fn read_file(file: &Workspace) -> Result<Vec<u8>, SdkError> {
    artifacts::read_ref(&artifacts::FileRef {
        artifact: None,
        path: file.path.clone(),
        handle: file.shown.clone(),
    })
    .await
}

pub(super) fn read(call: Call) -> Result<PreparedCall, SdkError> {
    let as_bytes = read_as(&call.options)?;
    let file = workspace_path(call.options.get("path"), "path", &call.env)?;
    let check = direct(
        "read",
        json!({ "path": file.path_arg() }),
        file.shown.clone(),
    );
    let resource = call.options["path"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    Ok(prepared(
        vec![check],
        resource,
        Box::pin(async move { Ok(content_value(&read_file(&file).await?, as_bytes)) }),
    ))
}

#[expect(clippy::result_large_err, reason = "the file queue's job signature")]
pub(super) fn write(call: Call) -> Result<PreparedCall, SdkError> {
    let bytes = payload_bytes(call.options.get("data"))?;
    let file = workspace_path(call.options.get("path"), "path", &call.env)?;
    // Content is irrelevant to path policy and can be large.
    let check = direct(
        "write",
        json!({ "path": file.path_arg(), "content": "" }),
        file.shown.clone(),
    );
    let resource = call.options["path"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let (env, services) = (call.env, call.services);
    Ok(prepared(
        vec![check],
        resource,
        Box::pin(async move {
            let broken = |error: std::io::Error| io_failed(&error, &file.shown);
            // Asked before queueing: calls made together all see the file as it was.
            let existed = std::fs::metadata(&file.path).is_ok();
            // Writes of one file land in the order the script made them.
            let path = file.path.clone();
            let job = move || {
                Ok(path
                    .parent()
                    .map_or(Ok(()), std::fs::create_dir_all)
                    .and_then(|()| std::fs::write(&path, &bytes)))
            };
            services
                .files
                .run(&file.path, &env.cancel, job)
                .await
                .map_err(|error| failed(error.to_string()))?
                .map_err(broken)?;
            let entry = format!("file {}", file.shown);
            env.change(|changes| {
                if existed {
                    changes.updated.push(entry);
                } else {
                    changes.created.push(entry);
                }
            });
            Ok(file.shown.into())
        }),
    ))
}

/// The files a `transform` will see: `\n` line endings and no BOM, as the edits see them.
async fn read_for_transform(files: &[EditFile]) -> Result<Vec<Value>, SdkError> {
    let mut staged = Vec::new();
    let mut total = 0;
    for file in files {
        let bytes = read_file(&Workspace {
            path: file.path.clone(),
            shown: file.shown.clone(),
        })
        .await?;
        total += bytes.len();
        if total > SCRIPT_EDIT_MAX_BYTES {
            return Err(failed(format!(
                "the files exceed {} per call. Narrow the glob.",
                format_byte_size(SCRIPT_EDIT_MAX_BYTES as u64)
            )));
        }
        let raw = String::from_utf8_lossy(&bytes);
        if raw.contains('\0') {
            return Err(failed(format!(
                "{} appears to be a binary file.",
                file.shown
            )));
        }
        staged.push(json!({
            "path": file.shown,
            "text": normalize(raw.strip_prefix('\u{feff}').unwrap_or(&raw)),
            "version": edits::file_version(&raw),
        }));
    }
    Ok(staged)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Edits,
    /// The first call of a `transform`: read the files.
    Stage,
    /// The second: write what the script computed.
    Commit,
}

struct Target {
    parsed: ParsedEdit,
    target: String,
    glob: bool,
    version: Option<String>,
}

/// The `path` or `glob` of an edit or of the call.
fn target_of(record: &Map<String, Value>, label: &str) -> Result<Option<(String, bool)>, SdkError> {
    let keys: Vec<&str> = ["path", "glob"]
        .into_iter()
        .filter(|key| record.contains_key(*key))
        .collect();
    match keys[..] {
        [] => Ok(None),
        [key] => match record[key].as_str() {
            Some(target) if !nerve_compat::text::trim(target).is_empty() => {
                Ok(Some((target.to_string(), key == "glob")))
            }
            _ => Err(invalid(format!(
                "{label}.{key} must be a non-empty string."
            ))),
        },
        _ => Err(invalid(format!("{label} takes path or glob, not both."))),
    }
}

fn whole(text: String) -> ParsedEdit {
    ParsedEdit {
        index: 0,
        edit: TextEdit::Whole { text },
        count: None,
    }
}

fn parse_targets(options: &Map<String, Value>) -> Result<(Mode, Vec<Target>, bool), SdkError> {
    let dry_run = edits::dry_run(options)?;
    let shared = target_of(options, "files.edit")?;
    let staging = options.get("stage") == Some(&Value::Bool(true));
    if options.contains_key("transform") && !staging {
        return Err(invalid("transform must be a function."));
    }
    let contents = options.get("contents");
    if staging || contents.is_some() {
        if options.contains_key("edits") {
            return Err(invalid(
                "transform cannot be combined with edits: make two files.edit calls, or do all of it in transform.",
            ));
        }
        if staging {
            let Some((target, glob)) = shared else {
                return Err(invalid("transform needs a path or glob next to it."));
            };
            // Stands for the transform in the record while its result is not known.
            let target = Target {
                parsed: whole("(transform)".to_string()),
                target,
                glob,
                version: None,
            };
            return Ok((Mode::Stage, vec![target], false));
        }
        let Some(contents) = contents.and_then(Value::as_array) else {
            return Err(invalid("contents must be an array."));
        };
        let targets = contents
            .iter()
            .map(|raw| {
                let field = |key| raw.get(key).and_then(Value::as_str);
                match (field("path"), field("text"), field("version")) {
                    (Some(path), Some(text), Some(version)) => Ok(Target {
                        parsed: whole(normalize(text)),
                        target: path.to_string(),
                        glob: false,
                        version: Some(version.to_string()),
                    }),
                    _ => Err(invalid("transform must return a string or undefined.")),
                }
            })
            .collect::<Result<_, _>>()?;
        return Ok((Mode::Commit, targets, dry_run));
    }
    let Some(list) = options
        .get("edits")
        .and_then(Value::as_array)
        .filter(|list| !list.is_empty())
    else {
        return Err(invalid("edits must be a non-empty array."));
    };
    let targets = list
        .iter()
        .enumerate()
        .map(|(index, raw)| {
            let parsed = parse_edit(raw, index, &["path", "glob"])?;
            let own = match raw.as_object() {
                Some(record) => target_of(record, &format!("edits[{index}]"))?,
                None => None,
            };
            let Some((target, glob)) = own.or_else(|| shared.clone()) else {
                return Err(invalid(format!(
                    "edits[{index}] needs a path or glob, on the edit or on the call."
                )));
            };
            Ok(Target {
                parsed,
                target,
                glob,
                version: None,
            })
        })
        .collect::<Result<_, _>>()?;
    Ok((Mode::Edits, targets, dry_run))
}

/// Resolves globs before the call runs, so that every file is checked as the direct
/// `edit` tool.
pub(super) async fn edit(call: Call) -> Result<PreparedCall, SdkError> {
    let (mode, targets, dry_run) = parse_targets(&call.options)?;
    let (env, services) = (call.env, Arc::clone(&call.services));
    let context = context(&env, &services);
    let mut resources: Vec<&str> = Vec::new();
    for target in &targets {
        if !resources.contains(&target.target.as_str()) {
            resources.push(&target.target);
        }
    }
    let resource = resources.join(", ");
    let mut planned = Vec::new();
    for target in targets {
        let glob = target.glob.then(|| target.target.clone());
        let paths = match &glob {
            None => vec![target.target.clone()],
            Some(glob) => {
                let limit = SCRIPT_EDIT_MAX_FILES as u64 + 1;
                let (paths, _) = find_paths(&context, &env, glob, None, limit).await?;
                let quoted = Value::from(glob.as_str());
                if paths.is_empty() {
                    return Err(not_found(format!("glob {quoted} matches no files.")));
                }
                if paths.len() > SCRIPT_EDIT_MAX_FILES {
                    return Err(invalid(format!(
                        "glob {quoted} matches more than {SCRIPT_EDIT_MAX_FILES} files; narrow it."
                    )));
                }
                paths
            }
        };
        let label = match glob {
            Some(_) => "glob".to_string(),
            None => format!("edits[{}].path", target.parsed.index),
        };
        let files = paths
            .into_iter()
            .map(|path| {
                let file = workspace_path(Some(&path.into()), &label, &env)?;
                Ok(EditFile {
                    path: file.path,
                    shown: file.shown,
                })
            })
            .collect::<Result<Vec<_>, SdkError>>()?;
        planned.push(Planned {
            parsed: target.parsed,
            files,
            glob,
            version: target.version,
        });
    }

    // One check per file, with every edit that may touch it.
    let mut by_path: Vec<(EditFile, Vec<Value>)> = Vec::new();
    for edit in &planned {
        for file in &edit.files {
            let change = json!({
                "oldText": edit.parsed.edit.needle(),
                "newText": edit.parsed.edit.replacement(),
            });
            match by_path.iter_mut().find(|(f, _)| f.path == file.path) {
                Some((_, changes)) => changes.push(change),
                None => by_path.push((file.clone(), vec![change])),
            }
        }
    }
    let checks: Vec<NestedCheck> = by_path
        .into_iter()
        .map(|(file, changes)| {
            let path = file.path.to_string_lossy().into_owned();
            direct(
                "edit",
                json!({ "path": path, "edits": changes }),
                file.shown,
            )
        })
        .collect();

    let mut call_out = prepared(checks, resource, Box::pin(async { Ok(Value::Null) }));
    let detail = call_out.edit.clone();
    call_out.run = Box::pin(async move {
        if mode == Mode::Stage {
            let files = planned.into_iter().next().map(|p| p.files);
            let staged = read_for_transform(&files.unwrap_or_default()).await?;
            return Ok(json!({ "staged": staged }));
        }
        let outcome = edits::apply(
            &services,
            &env.cancel,
            planned,
            dry_run,
            "Create it with files.write.",
        )
        .await?;
        let written: Vec<String> = outcome
            .written
            .iter()
            .map(|(file, _)| format!("file {}", file.shown))
            .collect();
        env.change(|changes| changes.updated.extend(written));
        edits::result(&env, outcome, dry_run, mode == Mode::Edits, &detail).await
    });
    Ok(call_out)
}
