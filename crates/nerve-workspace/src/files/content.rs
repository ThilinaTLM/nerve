//! Reading a file for the viewer, saving an edit and storing attachments.

use nerve_compat::path::RealPath as _;
use std::fs::{File, Metadata};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::UNIX_EPOCH;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nerve_contracts::{
    AttachmentUploadRequest, AttachmentUploadResponse, FilesystemFileQuery, FilesystemFileResponse,
    FilesystemFileSaveRequest,
};
use nerve_storage::files::{WriteOptions, atomic_replace};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{blocking, fs_failed, is_inside, media_mime_type, native_path, resolve, shaped};
use crate::ServiceError;

/// The largest file the editor saves and the most text the viewer reads.
pub const MAX_EDITABLE_FILE_BYTES: u64 = 1024 * 1024;
pub const ATTACHMENT_UPLOAD_MAX_BYTES: usize = 20 * 1024 * 1024;
/// The request body the attachment route accepts.
pub const ATTACHMENT_BODY_LIMIT: usize = ATTACHMENT_UPLOAD_MAX_BYTES.div_ceil(3) * 4 + 8192;
const MAX_IMAGE_BYTES: u64 = 5 * 1024 * 1024;
const LINES_BEFORE: u64 = 200;
const LINES_AFTER: u64 = 800;

const TEXT_EXTENSIONS: [&str; 34] = [
    "bash", "c", "cc", "conf", "cpp", "cs", "css", "csv",
    // SVG is text so that it can be edited; the client renders its preview.
    "svg", "env", "go", "h", "html", "htm", "java", "js", "json", "jsonc", "jsx", "log", "md",
    "mjs", "py", "rs", "sh", "sql", "svelte", "toml", "ts", "tsx", "txt", "xml", "yaml",
    "yml",
    // Kept with the list above.
];

fn is_text_extension(path: &Path) -> bool {
    path.extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .is_some_and(|extension| {
            extension == "zsh" || TEXT_EXTENSIONS.contains(&extension.as_str())
        })
}

fn head(path: &Path, bytes: u64) -> Result<Vec<u8>, ServiceError> {
    let file = File::open(path).map_err(fs_failed("open", path))?;
    let mut buffer = Vec::new();
    file.take(bytes)
        .read_to_end(&mut buffer)
        .map_err(fs_failed("read", path))?;
    Ok(buffer)
}

fn looks_textual(bytes: &[u8]) -> bool {
    !bytes.contains(&0) && std::str::from_utf8(bytes).is_ok_and(|text| !text.contains('\u{fffd}'))
}

fn revision(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The lines around `target`, split where Node's `readline` splits them.
fn line_window(path: &Path, target: u64) -> Result<(String, u64), ServiceError> {
    let first = target.saturating_sub(LINES_BEFORE).max(1);
    let last = target.saturating_add(LINES_AFTER);
    let file = File::open(path).map_err(fs_failed("open", path))?;
    let mut reader = BufReader::new(file);
    let mut lines: Vec<String> = Vec::new();
    let (mut start, mut size, mut number) = (first, 0u64, 0u64);
    let mut chunk = Vec::new();
    loop {
        chunk.clear();
        if reader
            .read_until(b'\n', &mut chunk)
            .map_err(fs_failed("read", path))?
            == 0
        {
            break;
        }
        let text = String::from_utf8_lossy(&chunk);
        let text = text.strip_suffix('\n').unwrap_or(&text);
        let text = text.strip_suffix('\r').unwrap_or(text);
        for line in text.split(['\r', '\u{2028}', '\u{2029}']) {
            number += 1;
            if number < first {
                continue;
            }
            let bytes = line.len() as u64 + 1;
            if number > last || (!lines.is_empty() && size + bytes > MAX_EDITABLE_FILE_BYTES) {
                return Ok((lines.join("\n"), start));
            }
            if lines.is_empty() {
                start = number;
            }
            lines.push(line.to_string());
            size += bytes;
        }
    }
    Ok((lines.join("\n"), start))
}

/// `stats.mtimeMs`.
pub(super) fn modified_ms(info: &Metadata) -> f64 {
    info.modified()
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .map_or(0.0, |since| {
            since.as_secs() as f64 * 1000.0 + f64::from(since.subsec_nanos()) / 1e6
        })
}

fn read(directory: &Path, query: &FilesystemFileQuery) -> Result<Value, ServiceError> {
    let root = resolve(directory, "");
    let target = native_path(&root, &query.path);
    let info = std::fs::metadata(&target).map_err(fs_failed("stat", &target))?;
    let link = std::fs::symlink_metadata(&target).map_err(fs_failed("lstat", &target))?;
    let real_root = root.realpath().map_err(fs_failed("realpath", &root))?;
    let real_target = target.realpath().map_err(fs_failed("realpath", &target))?;
    let shown = target.to_string_lossy().into_owned();
    if info.is_dir() {
        return Err(ServiceError::internal(format!("{shown} is a directory.")));
    }
    let inside = is_inside(&root, &target);
    let editable = inside && is_inside(&real_root, &real_target) && !link.file_type().is_symlink();
    let relative = match target.strip_prefix(&root) {
        Ok(relative) if inside => relative.to_string_lossy().into_owned(),
        _ => shown.clone(),
    }
    .replace('\\', "/");
    let mime = media_mime_type(&shown);
    let kind = mime
        .and_then(|mime| mime.split_once('/'))
        .map(|(kind, _)| kind);
    let mut file = json!({
        "projectId": query.project_id,
        "path": shown,
        "relativePath": relative,
        "name": target.file_name().map(|name| name.to_string_lossy()).unwrap_or_default(),
        "size": info.len(),
        "mtimeMs": modified_ms(&info),
        "binary": false,
        "truncated": false,
        "editable": false,
    });
    if let Some(kind @ ("video" | "audio")) = kind {
        file["type"] = kind.into();
        file["mimeType"] = mime.into();
        return Ok(file);
    }
    if kind == Some("image") {
        file["mimeType"] = mime.into();
        if info.len() > MAX_IMAGE_BYTES {
            file["type"] = "binary".into();
            file["binary"] = true.into();
            file["truncated"] = true.into();
        } else {
            file["type"] = "image".into();
            file["dataBase64"] = STANDARD.encode(head(&target, info.len())?).into();
        }
        return Ok(file);
    }
    let mut bytes = head(&target, info.len().min(MAX_EDITABLE_FILE_BYTES + 1))?;
    let truncated = info.len() > MAX_EDITABLE_FILE_BYTES;
    if truncated {
        bytes.truncate(MAX_EDITABLE_FILE_BYTES as usize);
    }
    let valid = looks_textual(&bytes);
    let textual = is_text_extension(&target) || valid;
    let line = query.line.filter(|line| *line > 0);
    file["type"] = if textual { "text" } else { "binary" }.into();
    file["binary"] = (!textual).into();
    file["truncated"] = truncated.into();
    file["editable"] = (textual && valid && !truncated && editable).into();
    if textual {
        let (text, start) = match line.filter(|_| truncated) {
            Some(line) => line_window(&target, line)?,
            None => (String::from_utf8_lossy(&bytes).into_owned(), 1),
        };
        file["text"] = text.into();
        file["lineStart"] = start.into();
        if let Some(line) = query.line {
            file["targetLine"] = line.into();
        }
    }
    if textual && valid && !truncated {
        file["revision"] = revision(&bytes).into();
    }
    Ok(file)
}

/// The file at `query.path` of the project at `directory`; paths outside the
/// project can be read but not edited.
pub async fn file_content(
    directory: PathBuf,
    query: FilesystemFileQuery,
) -> Result<FilesystemFileResponse, ServiceError> {
    blocking(move || shaped(read(&directory, &query)?)).await
}

fn not_editable(message: impl Into<String>) -> ServiceError {
    ServiceError::new(400, "FILE_NOT_EDITABLE", message)
}

fn outside(message: &str) -> ServiceError {
    ServiceError::new(403, "FILE_PATH_OUTSIDE_PROJECT", message)
}

fn too_large(message: String) -> ServiceError {
    ServiceError::new(413, "FILE_TOO_LARGE", message)
}

fn save_failed(error: std::io::Error, syscall: &str, path: &Path) -> ServiceError {
    match error.kind() {
        std::io::ErrorKind::NotFound => ServiceError::new(404, "FILE_NOT_FOUND", "File not found."),
        std::io::ErrorKind::PermissionDenied => ServiceError::new(
            403,
            "FILE_PERMISSION_DENIED",
            "The file could not be written because permission was denied.",
        ),
        _ => fs_failed(syscall, path)(error),
    }
}

/// What must hold of the file at the moment it is replaced.
fn check_target(root: &Path, target: &Path, expected: &str) -> Result<WriteOptions, ServiceError> {
    let link = std::fs::symlink_metadata(target).map_err(|e| save_failed(e, "lstat", target))?;
    if link.file_type().is_symlink() {
        return Err(not_editable("Symbolic links cannot be edited."));
    }
    let real = target
        .realpath()
        .map_err(|e| save_failed(e, "realpath", target))?;
    if !is_inside(root, &real) {
        return Err(outside("File path escapes the project."));
    }
    let info = std::fs::metadata(&real).map_err(|e| save_failed(e, "stat", &real))?;
    if !info.is_file() {
        return Err(not_editable(format!(
            "{} is not a regular file.",
            real.display()
        )));
    }
    if info.len() > MAX_EDITABLE_FILE_BYTES {
        return Err(too_large(format!(
            "File exceeds the {MAX_EDITABLE_FILE_BYTES} byte edit limit."
        )));
    }
    let mut current = Vec::new();
    File::open(&real)
        .and_then(|file| file.take(info.len()).read_to_end(&mut current))
        .map_err(|e| save_failed(e, "open", &real))?;
    if !looks_textual(&current) {
        return Err(not_editable(
            "Binary or invalid UTF-8 files cannot be edited.",
        ));
    }
    if revision(&current) != expected {
        return Err(ServiceError::new(
            409,
            "FILE_REVISION_CONFLICT",
            "File changed on disk. Refresh it before saving.",
        ));
    }
    #[cfg(unix)]
    let mode = Some(std::os::unix::fs::PermissionsExt::mode(&info.permissions()));
    #[cfg(not(unix))]
    let mode = None;
    Ok(WriteOptions {
        mode,
        ..WriteOptions::default()
    })
}

/// Replaces a text file of the project if it still has the revision the client
/// edited, and answers with the file as it is now.
pub async fn save_file_content(
    directory: PathBuf,
    request: Value,
) -> Result<FilesystemFileResponse, ServiceError> {
    let request: FilesystemFileSaveRequest = nerve_contracts::decode(&request).map_err(|_| {
        ServiceError::new(
            400,
            "INVALID_FILE_SAVE_REQUEST",
            "The file save request is invalid.",
        )
    })?;
    if request.text.len() as u64 > MAX_EDITABLE_FILE_BYTES {
        return Err(too_large(format!(
            "File content exceeds the {MAX_EDITABLE_FILE_BYTES} byte edit limit."
        )));
    }
    let project = resolve(&directory, "");
    let root = project
        .realpath()
        .map_err(|e| save_failed(e, "realpath", &project))?;
    let target = native_path(&root, &request.path);
    if !is_inside(&root, &target) {
        return Err(outside("File path escapes the project."));
    }
    let refused = Arc::new(Mutex::new(None));
    let (held, checked_root, expected) = (
        Arc::clone(&refused),
        root.clone(),
        request.expected_revision.clone(),
    );
    let text = request.text.into_bytes();
    let written = atomic_replace(
        &target,
        move |resolved| {
            check_target(&checked_root, resolved, &expected).map_err(|error| {
                *held.lock().unwrap_or_else(PoisonError::into_inner) = Some(error);
                std::io::Error::other("the file may not be replaced")
            })
        },
        move |file| file.write_all(&text),
    )
    .await;
    if let Err(error) = written {
        let refused = refused
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        return Err(refused.unwrap_or_else(|| save_failed(error, "rename", &target)));
    }
    let query = FilesystemFileQuery {
        project_id: request.project_id,
        path: target.to_string_lossy().into_owned(),
        line: None,
    };
    file_content(directory, query).await
}

fn image_extension(mime: &str) -> Option<&'static str> {
    Some(match mime {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        "image/bmp" => "bmp",
        "image/tiff" => "tiff",
        "image/avif" => "avif",
        _ => return None,
    })
}

/// Node's `extname`: from the last dot of the file name, unless it leads it.
fn extname(name: &str) -> &str {
    let base = name.rsplit('/').next().unwrap_or_default();
    match base.rfind('.') {
        Some(dot) if dot > 0 && base != ".." => &base[dot..],
        _ => "",
    }
}

fn slug(name: Option<&str>) -> String {
    let trimmed = name.map(nerve_compat::text::trim).unwrap_or_default();
    let base = if trimmed.is_empty() {
        "attachment".to_string()
    } else {
        trimmed.replacen(extname(trimmed), "", 1)
    };
    let mut slug = String::new();
    for c in nerve_compat::text::to_lower_case(&base).chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug: String = slug.trim_matches('-').chars().take(64).collect();
    if slug.is_empty() {
        "attachment".to_string()
    } else {
        slug
    }
}

/// `20261225T101112Z`.
fn timestamp(now_ms: i64) -> String {
    let iso = nerve_compat::date::to_iso_string(now_ms).unwrap_or_default();
    let whole = iso.split('.').next().unwrap_or_default();
    format!("{}Z", whole.replace(['-', ':'], ""))
}

/// Stores an attachment below `images` and answers with its path.
pub async fn save_attachment(
    images: PathBuf,
    input: Value,
) -> Result<AttachmentUploadResponse, ServiceError> {
    let too_large = || {
        ServiceError::new(
            413,
            "ATTACHMENT_TOO_LARGE",
            "Attachments must be 20 MiB or smaller.",
        )
    };
    let invalid = |message: &str| ServiceError::new(422, "INVALID_ATTACHMENT", message);
    if input
        .get("dataBase64")
        .and_then(Value::as_str)
        .is_some_and(|data| data.len() > ATTACHMENT_UPLOAD_MAX_BYTES.div_ceil(3) * 4)
    {
        return Err(too_large());
    }
    let request: AttachmentUploadRequest =
        nerve_contracts::decode(&input).map_err(|_| invalid("Invalid attachment request."))?;
    let encoded = &request.data_base64;
    let padding = if encoded.ends_with("==") {
        2
    } else {
        usize::from(encoded.ends_with('='))
    };
    if (encoded.len() * 3 / 4).saturating_sub(padding) > ATTACHMENT_UPLOAD_MAX_BYTES {
        return Err(too_large());
    }
    let data = STANDARD
        .decode(encoded)
        .map_err(|_| invalid("Invalid attachment encoding."))?;
    let supplied = request.name.as_deref().unwrap_or_default();
    let supplied = extname(supplied)
        .get(1..)
        .unwrap_or_default()
        .to_lowercase();
    let extension = match image_extension(&request.type_.to_lowercase()) {
        Some(extension) => extension.to_string(),
        None if (1..=16).contains(&supplied.len())
            && supplied.bytes().all(|b| b.is_ascii_alphanumeric()) =>
        {
            supplied
        }
        None => "bin".to_string(),
    };
    let now = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64);
    let stem = format!("{}-{}", slug(request.name.as_deref()), timestamp(now));
    blocking(move || {
        let mut directory = std::fs::DirBuilder::new();
        directory.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut directory, 0o700);
        directory
            .create(&images)
            .map_err(fs_failed("mkdir", &images))?;
        for attempt in 1..=100 {
            let suffix = match attempt {
                1 => String::new(),
                attempt => format!("-{attempt}"),
            };
            let path = images.join(format!("{stem}{suffix}.{extension}"));
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            match options.open(&path) {
                Ok(mut file) => {
                    file.write_all(&data).map_err(fs_failed("write", &path))?;
                    return shaped(json!({ "path": path.to_string_lossy() }));
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(fs_failed("open", &path)(error)),
            }
        }
        Err(ServiceError::new(
            409,
            "ATTACHMENT_NAME_COLLISION",
            "Could not store the attachment because too many files share its name. Try again.",
        ))
    })
    .await
}

#[cfg(test)]
#[path = "tests/content.rs"]
mod tests;
