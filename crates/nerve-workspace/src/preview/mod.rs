//! HTML previews: a draft served under a capability URL, with the project's
//! assets beside it.

use nerve_compat::path::RealPath as _;
mod document;

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nerve_contracts::{HtmlPreviewCreateRequest, HtmlPreviewCreateResponse};
use serde_json::{Value, json};

use crate::ServiceError;
use crate::files::{fs_failed, is_inside, project_directory, resolve};
use crate::ports::Projects;

pub use document::prepare_document;

const IDLE: Duration = Duration::from_secs(15 * 60);
const MAX_SESSIONS: usize = 64;
const MAX_DRAFT_BYTES: usize = 1024 * 1024;
const MAX_ASSET_BYTES: u64 = 10 * 1024 * 1024;
/// The largest request body of the create route.
pub const PREVIEW_BODY_LIMIT: usize = 7 * 1024 * 1024;

struct Session {
    project_id: String,
    directory: PathBuf,
    root: PathBuf,
    html: Arc<str>,
    /// Category and origin of what the user allowed.
    approvals: Vec<(String, String)>,
    accessed: Instant,
}

/// A response of a capability URL.
#[derive(Debug)]
pub struct PreviewResource {
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

#[derive(Clone)]
pub struct HtmlPreviews {
    projects: Arc<dyn Projects>,
    sessions: Arc<Mutex<HashMap<String, Session>>>,
}

fn invalid(message: &str) -> ServiceError {
    ServiceError::new(400, "INVALID_PREVIEW", message)
}

fn missing() -> ServiceError {
    ServiceError::new(404, "PREVIEW_NOT_FOUND", "Preview resource unavailable.")
}

/// A project-relative path with `.` and `..` folded away.
fn project_path(path: &str) -> Result<String, ServiceError> {
    let drive = path.as_bytes();
    if path.is_empty()
        || path.contains(['\0', '\\'])
        || path.starts_with('/')
        || (drive.len() >= 2 && drive[0].is_ascii_alphabetic() && drive[1] == b':')
    {
        return Err(invalid("Expected a project-relative path."));
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            ".." => {
                if parts.pop().is_none() {
                    return Err(invalid("Path escapes the project."));
                }
            }
            "" | "." => {}
            part => parts.push(part),
        }
    }
    if parts.is_empty() {
        return Err(invalid("Expected a file path."));
    }
    Ok(parts.join("/"))
}

fn asset_mime(path: &Path) -> Option<&'static str> {
    Some(match path.extension()?.to_str()?.to_lowercase().as_str() {
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "svg" => "image/svg+xml",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => return None,
    })
}

#[cfg(unix)]
fn same_file(left: &std::fs::Metadata, right: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    left.dev() == right.dev() && left.ino() == right.ino()
}

#[cfg(not(unix))]
fn same_file(_: &std::fs::Metadata, _: &std::fs::Metadata) -> bool {
    true
}

/// Opens a regular file of the project whose real path stays inside it, also
/// after it is open. With `mime`, the real file must be of that type.
fn open_project_file(root: &Path, path: &str, mime: Option<&str>) -> Result<File, ServiceError> {
    let requested = resolve(root, path);
    let real = || {
        let real = requested
            .realpath()
            .map_err(fs_failed("realpath", &requested))?;
        if !is_inside(root, &real) || mime.is_some_and(|mime| asset_mime(&real) != Some(mime)) {
            return Err(missing());
        }
        Ok(real)
    };
    let target = real()?;
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NOFOLLOW);
    let file = options
        .open(&target)
        .map_err(|error| ServiceError::internal(error.to_string()))?;
    let canonical = real()?;
    let opened = file.metadata()?;
    let current = std::fs::metadata(&canonical)?;
    if canonical != target || !opened.is_file() || !same_file(&opened, &current) {
        return Err(missing());
    }
    Ok(file)
}

/// `encodeURIComponent`.
fn encode_component(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// `decodeURIComponent`; `None` for what it throws on.
fn decode_component(text: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let high = char::from(rest.next()?).to_digit(16)?;
        let low = char::from(rest.next()?).to_digit(16)?;
        bytes.push((high * 16 + low) as u8);
    }
    String::from_utf8(bytes).ok()
}

impl HtmlPreviews {
    pub fn new(projects: Arc<dyn Projects>) -> Self {
        Self {
            projects,
            sessions: Arc::default(),
        }
    }

    fn sessions(&self) -> MutexGuard<'_, HashMap<String, Session>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn expire(sessions: &mut HashMap<String, Session>) {
        sessions.retain(|_, session| session.accessed.elapsed() < IDLE);
    }

    /// A preview of a draft of `path`, for the daemon at `origin`.
    pub fn create(
        &self,
        input: &Value,
        origin: &str,
    ) -> Result<HtmlPreviewCreateResponse, ServiceError> {
        let request: HtmlPreviewCreateRequest =
            nerve_contracts::decode(input).map_err(|_| invalid("Invalid HTML preview request."))?;
        if request.text.len() > MAX_DRAFT_BYTES {
            return Err(invalid("Preview draft exceeds 1 MiB."));
        }
        let path = project_path(&request.path)?;
        let lower = path.to_ascii_lowercase();
        if !lower.ends_with(".html") && !lower.ends_with(".htm") {
            return Err(invalid("Expected an HTML file."));
        }
        let approvals: Vec<(String, String)> = request
            .approvals
            .unwrap_or_default()
            .into_iter()
            .map(|approval| {
                let category = serde_json::to_value(approval.category)
                    .ok()
                    .and_then(|value| value.as_str().map(str::to_owned))
                    .unwrap_or_default();
                (category, approval.origin)
            })
            .collect();
        if approvals.iter().any(|(_, approved)| approved == origin) {
            return Err(invalid("The daemon origin cannot be approved."));
        }
        let directory = project_directory(self.projects.as_ref(), &request.project_id)?;
        let root = directory
            .realpath()
            .map_err(|error| ServiceError::internal(error.to_string()))?;
        open_project_file(&root, &path, None)?;
        let mut random = [0u8; 32];
        getrandom::fill(&mut random).map_err(|error| ServiceError::internal(error.to_string()))?;
        let id: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let folder = match path.rsplit_once('/') {
            Some((folder, _)) => {
                let encoded: Vec<String> = folder.split('/').map(encode_component).collect();
                format!("{}/", encoded.join("/"))
            }
            None => String::new(),
        };
        let base = format!("/html-preview/{id}/assets/{folder}");
        let html = prepare_document(&request.text, &base).into();
        let mut sessions = self.sessions();
        Self::expire(&mut sessions);
        if sessions.len() >= MAX_SESSIONS {
            return Err(ServiceError::new(
                429,
                "PREVIEW_LIMIT",
                "Too many active previews.",
            ));
        }
        sessions.insert(
            id.clone(),
            Session {
                project_id: request.project_id,
                directory,
                root,
                html,
                approvals,
                accessed: Instant::now(),
            },
        );
        serde_json::from_value(json!({ "id": id, "url": format!("/html-preview/{id}/document") }))
            .map_err(|error| ServiceError::internal(error.to_string()))
    }

    pub fn revoke(&self, id: &str) {
        self.sessions().remove(id);
    }

    /// The document, or with `asset` (still percent-encoded) a file beside it.
    /// `head` leaves the body out.
    pub fn resource(
        &self,
        id: &str,
        asset: Option<&str>,
        origin: &str,
        head: bool,
    ) -> Result<PreviewResource, ServiceError> {
        let (project_id, directory, root, html, approvals) = {
            let mut sessions = self.sessions();
            Self::expire(&mut sessions);
            let session = sessions.get_mut(id).ok_or_else(missing)?;
            session.accessed = Instant::now();
            (
                session.project_id.clone(),
                session.directory.clone(),
                session.root.clone(),
                Arc::clone(&session.html),
                session.approvals.clone(),
            )
        };
        let current = project_directory(self.projects.as_ref(), &project_id);
        if current.ok().as_ref() != Some(&directory)
            || directory.realpath().ok().as_ref() != Some(&root)
        {
            self.revoke(id);
            return Err(missing());
        }
        let prefix = format!("{origin}/html-preview/{id}/assets/");
        let mut headers = vec![
            ("cache-control", "no-store".to_string()),
            ("referrer-policy", "no-referrer".to_string()),
            ("x-content-type-options", "nosniff".to_string()),
            // The sandboxed frame has an opaque origin, so fonts, module
            // scripts and other CORS loads need this.
            ("access-control-allow-origin", "*".to_string()),
        ];
        let Some(asset) = asset else {
            let sources = |category: &str| {
                std::iter::once(prefix.as_str())
                    .chain(
                        approvals
                            .iter()
                            .filter(|(allowed, _)| allowed == category)
                            .map(|(_, origin)| origin.as_str()),
                    )
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            headers.push(("content-type", "text/html; charset=utf-8".to_string()));
            headers.push((
                "content-security-policy",
                format!(
                    "default-src 'none'; sandbox allow-scripts; base-uri {prefix}; script-src 'unsafe-inline' {}; style-src 'unsafe-inline' {}; img-src data: blob: {}; font-src data: blob: {}; connect-src 'none'; object-src 'none'; frame-src 'none'; worker-src 'none'; form-action 'none'",
                    sources("script"),
                    sources("style"),
                    sources("image"),
                    sources("font"),
                ),
            ));
            let body = if head {
                Vec::new()
            } else {
                html.as_bytes().to_vec()
            };
            return Ok(PreviewResource { headers, body });
        };
        headers.push((
            "content-security-policy",
            "default-src 'none'; sandbox; style-src 'unsafe-inline'; frame-ancestors 'none'"
                .to_string(),
        ));
        let path = decode_component(asset)
            .and_then(|path| project_path(&path).ok())
            .ok_or_else(missing)?;
        let mime = asset_mime(Path::new(&path)).ok_or_else(missing)?;
        let file = open_project_file(&root, &path, Some(mime)).map_err(|_| missing())?;
        let info = file.metadata()?;
        if !info.is_file() || info.len() > MAX_ASSET_BYTES {
            return Err(missing());
        }
        headers.push(("content-type", mime.to_string()));
        let mut body = Vec::new();
        if !head {
            // Bounded, also when the file grows meanwhile.
            file.take(MAX_ASSET_BYTES + 1).read_to_end(&mut body)?;
            if body.len() as u64 > MAX_ASSET_BYTES {
                return Err(missing());
            }
        }
        Ok(PreviewResource { headers, body })
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
