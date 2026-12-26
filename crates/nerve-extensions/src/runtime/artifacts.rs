//! Artifacts: files a script produces, kept in one folder per conversation. Scripts name
//! them with handles: `artifact:<name>` for the folder, anything else is a workspace path.

use super::edits::{self, EditFile, Planned};
use super::text_edits::parse_edit;
use super::{
    Call, bytes_value, content_value, failed, invalid, io_failed, not_found, payload_bytes,
    prepared, read_as,
};
use crate::quick::{PreparedCall, RunEnv, SdkError};
use nerve_compat::number::format_byte_size;
use regex::Regex;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::UNIX_EPOCH;

/// Files crossing the JSON bridge, and the largest file read into the sandbox.
pub(crate) const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
const PREFIX: &str = "artifact:";
const MAX_LISTED_NAMES: usize = 10;

static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\p{L}\p{N}_][\p{L}\p{N} ._-]{0,127}$").expect("pattern"));

pub(crate) fn is_artifact_name(name: &str) -> bool {
    NAME.is_match(name) && !name.ends_with(' ')
}

pub(crate) async fn write(env: &RunEnv, name: &str, bytes: &[u8]) -> Result<String, SdkError> {
    env.write_artifact(name, bytes).await?;
    Ok(format!("{PREFIX}{name}"))
}

pub(crate) fn assert_name(name: Option<&Value>) -> Result<String, SdkError> {
    match name.and_then(Value::as_str) {
        Some(name) if is_artifact_name(name) => Ok(name.to_string()),
        _ => Err(invalid(format!(
            "Invalid artifact name {}: use 1-128 letters, digits, spaces, '.', '_' or '-' (no folders, no leading dot).",
            name.map_or_else(
                || "undefined".to_string(),
                nerve_compat::json::stringify_value
            )
        ))),
    }
}

/// `name` or `artifact:name` to the bare, validated name.
pub(super) fn name_of(value: Option<&Value>) -> Result<String, SdkError> {
    match value
        .and_then(Value::as_str)
        .and_then(|s| s.strip_prefix(PREFIX))
    {
        Some(bare) => assert_name(Some(&Value::from(bare))),
        None => assert_name(value),
    }
}

/// `name_of` for `artifacts.*`: a path gets a pointer to `files.*`.
fn own_name(value: Option<&Value>) -> Result<String, SdkError> {
    name_of(value).map_err(|mut error| {
        if value
            .and_then(Value::as_str)
            .is_some_and(|s| s.contains(['\\', '/']))
        {
            error
                .message
                .push_str(" For a workspace file use files.* instead.");
        }
        error
    })
}

/// Media type from the file extension, `application/octet-stream` when unknown.
pub(crate) fn media_type_for(name: &str) -> &'static str {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let extension = match base.rfind('.') {
        Some(dot) if dot > 0 => base[dot..].to_lowercase(),
        _ => String::new(),
    };
    match extension.as_str() {
        ".png" => "image/png",
        ".jpg" | ".jpeg" => "image/jpeg",
        ".gif" => "image/gif",
        ".webp" => "image/webp",
        ".svg" => "image/svg+xml",
        ".bmp" => "image/bmp",
        ".avif" => "image/avif",
        ".mp4" | ".m4v" => "video/mp4",
        ".webm" => "video/webm",
        ".ogv" => "video/ogg",
        ".mov" => "video/quicktime",
        ".mkv" => "video/x-matroska",
        ".mp3" => "audio/mpeg",
        ".wav" => "audio/wav",
        ".ogg" | ".oga" | ".opus" => "audio/ogg",
        ".m4a" => "audio/mp4",
        ".aac" => "audio/aac",
        ".flac" => "audio/flac",
        ".weba" => "audio/webm",
        ".pdf" => "application/pdf",
        ".txt" => "text/plain",
        ".md" => "text/markdown",
        ".csv" => "text/csv",
        ".json" => "application/json",
        ".zip" => "application/zip",
        ".docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        ".xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ".pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}

/// Writes `dir/name`, creating the folder; only the user may read either.
pub(crate) async fn write_private(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt;
    let mut folder = tokio::fs::DirBuilder::new();
    folder.recursive(true);
    #[cfg(unix)]
    folder.mode(0o700);
    folder.create(dir).await?;
    let mut options = tokio::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(dir.join(name)).await?;
    file.write_all(bytes).await?;
    file.flush().await
}

/// A file a handle names.
#[derive(Clone, Debug)]
pub(crate) struct FileRef {
    pub artifact: Option<String>,
    pub path: PathBuf,
    pub handle: String,
}

pub(super) fn artifact_ref(env: &RunEnv, name: &str) -> Result<FileRef, SdkError> {
    Ok(FileRef {
        artifact: Some(name.to_string()),
        path: env.artifact_dir()?.join(name),
        handle: format!("{PREFIX}{name}"),
    })
}

pub(crate) fn parse_handle(handle: Option<&Value>, env: &RunEnv) -> Result<FileRef, SdkError> {
    let Some(handle) = handle
        .and_then(Value::as_str)
        .filter(|h| !nerve_compat::text::trim(h).is_empty())
    else {
        return Err(invalid(
            "A file handle is `artifact:<name>` or a workspace path string.",
        ));
    };
    match handle.strip_prefix(PREFIX) {
        Some(name) => artifact_ref(env, &assert_name(Some(&Value::from(name)))?),
        None => Ok(FileRef {
            artifact: None,
            path: nerve_tools::exec::path::resolve_tool_path(&env.host.cwd, handle),
            handle: handle.to_string(),
        }),
    }
}

/// Reads a handle's regular file of at most [`MAX_FILE_BYTES`].
pub(crate) async fn read_ref(file: &FileRef) -> Result<Vec<u8>, SdkError> {
    let info = match &file.artifact {
        Some(_) => tokio::fs::symlink_metadata(&file.path).await,
        None => tokio::fs::metadata(&file.path).await,
    };
    let info = match info {
        Ok(info) => info,
        Err(error) if error.kind() == ErrorKind::NotFound => return Err(missing(file).await),
        Err(error) => return Err(io_failed(&error, &file.handle)),
    };
    if !info.is_file() {
        return Err(failed(format!("Not a regular file: {}", file.handle)));
    }
    if info.len() > MAX_FILE_BYTES {
        return Err(failed(format!(
            "{} is {}; the limit is {}. Process it with the bash or python tools instead.",
            file.handle,
            format_byte_size(info.len()),
            format_byte_size(MAX_FILE_BYTES)
        )));
    }
    tokio::fs::read(&file.path)
        .await
        .map_err(|error| io_failed(&error, &file.handle))
}

/// A missing file by its handle; for artifacts it lists what exists.
pub(crate) async fn missing(file: &FileRef) -> SdkError {
    let Some(name) = &file.artifact else {
        return not_found(format!("file not found: {}", file.handle));
    };
    let mut names = Vec::new();
    let mut total = 0;
    if let Some(dir) = file.path.parent()
        && let Ok(mut entries) = tokio::fs::read_dir(dir).await
    {
        while let Ok(Some(entry)) = entries.next_entry().await {
            total += 1;
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_artifact_name(&name) {
                names.push(name);
            }
        }
    }
    names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    names.truncate(MAX_LISTED_NAMES);
    let listed = if names.is_empty() {
        "(no artifacts yet)".to_string()
    } else if total > names.len() {
        format!("{}, +{} more", names.join(", "), total - names.len())
    } else {
        names.join(", ")
    };
    not_found(format!(
        "artifact \"{name}\" not found; artifacts.list() shows: {listed}"
    ))
}

async fn list(env: &RunEnv) -> Result<Vec<(String, Value)>, SdkError> {
    let dir = env.artifact_dir()?;
    let broken = |error: std::io::Error| io_failed(&error, "artifacts");
    let mut entries = match tokio::fs::read_dir(&dir).await {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(broken(error)),
    };
    let mut files = Vec::new();
    while let Some(entry) = entries.next_entry().await.map_err(broken)? {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !entry.file_type().await.map_err(broken)?.is_file() || !is_artifact_name(&name) {
            continue;
        }
        let info = tokio::fs::metadata(entry.path()).await.map_err(broken)?;
        let modified = info
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .and_then(|since| nerve_compat::date::to_iso_string(since.as_millis() as i64));
        let value = json!({
            "handle": format!("{PREFIX}{name}"),
            "name": name,
            "bytes": info.len(),
            "mediaType": media_type_for(&name),
            "modified": modified,
        });
        files.push((name, value));
    }
    files.sort_by(|a, b| nerve_compat::order::locale_compare(&a.0, &b.0));
    Ok(files)
}

/// `base-1.png`, `base-2.png`, ...: the first name not yet taken.
pub(crate) async fn fresh_name(
    env: &RunEnv,
    base: &str,
    extension: &str,
) -> Result<String, SdkError> {
    let mut taken: HashSet<String> = list(env).await?.into_iter().map(|f| f.0).collect();
    // Parallel renders in one run have not reached the folder yet.
    taken.extend(
        env.report
            .lock()
            .unwrap()
            .artifacts
            .iter()
            .filter_map(|a| a.handle.strip_prefix(PREFIX).map(str::to_string)),
    );
    let mut index = 1;
    loop {
        let name = format!("{base}-{index}{extension}");
        if !taken.contains(&name) {
            return Ok(name);
        }
        index += 1;
    }
}

pub(super) fn list_method(call: Call) -> PreparedCall {
    let env = call.env;
    prepared(
        Vec::new(),
        "artifacts",
        Box::pin(async move { Ok(list(&env).await?.into_iter().map(|f| f.1).collect()) }),
    )
}

pub(super) fn read_method(call: Call) -> Result<PreparedCall, SdkError> {
    let as_bytes = read_as(&call.options)?;
    let name = own_name(call.options.get("name"))?;
    let env = call.env;
    Ok(prepared(
        Vec::new(),
        format!("{PREFIX}{name}"),
        Box::pin(async move {
            let bytes = read_ref(&artifact_ref(&env, &name)?).await?;
            Ok(if as_bytes {
                bytes_value(&bytes)
            } else {
                content_value(&bytes, false)
            })
        }),
    ))
}

pub(super) fn write_method(call: Call) -> Result<PreparedCall, SdkError> {
    let name = own_name(call.options.get("name"))?;
    let bytes = payload_bytes(call.options.get("data"))?;
    let env = call.env;
    Ok(prepared(
        Vec::new(),
        format!("{PREFIX}{name}"),
        Box::pin(async move { Ok(write(&env, &name, &bytes).await?.into()) }),
    ))
}

pub(super) fn edit_method(call: Call) -> Result<PreparedCall, SdkError> {
    let Some(raw) = call
        .options
        .get("edits")
        .and_then(Value::as_array)
        .filter(|edits| !edits.is_empty())
    else {
        return Err(invalid("edits must be a non-empty array."));
    };
    let dry_run = edits::dry_run(&call.options)?;
    let name = own_name(call.options.get("name"))?;
    let parsed = raw
        .iter()
        .enumerate()
        .map(|(index, raw)| parse_edit(raw, index, &[]))
        .collect::<Result<Vec<_>, _>>()?;
    let resource = format!("{PREFIX}{name}");
    let mut call_out = prepared(Vec::new(), resource, Box::pin(async { Ok(Value::Null) }));
    let detail = call_out.edit.clone();
    let (env, services) = (call.env, call.services);
    call_out.run = Box::pin(async move {
        let file = artifact_ref(&env, &name)?;
        if tokio::fs::metadata(&file.path).await.is_err() {
            return Err(missing(&file).await);
        }
        let file = EditFile {
            path: file.path,
            shown: file.handle,
        };
        let planned = parsed
            .into_iter()
            .map(|parsed| Planned {
                parsed,
                files: vec![file.clone()],
                glob: None,
                version: None,
            })
            .collect();
        let outcome = edits::apply(
            &services,
            &env.cancel,
            planned,
            dry_run,
            "artifacts.list() shows the existing ones.",
        )
        .await?;
        for (file, content) in &outcome.written {
            env.report_artifact(&name, file.path.clone(), content);
        }
        edits::result(&env, outcome, dry_run, true, &detail).await
    });
    Ok(call_out)
}
