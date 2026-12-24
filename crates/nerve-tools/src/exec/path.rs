//! How the path arguments of tools are read: the spelling models use, and the resolution
//! that both permission targets and the file tools apply.

use std::path::{Component, Path, PathBuf};

/// `\u{a0}`, figure space and narrow no-break space become plain spaces.
fn plain_spaces(text: &str) -> String {
    text.replace(['\u{a0}', '\u{2007}', '\u{202f}'], " ")
}

fn home_dir() -> PathBuf {
    std::env::home_dir().unwrap_or_default()
}

/// Trims, normalizes to NFC, drops a leading `@` and expands `~`.
pub fn expand_input(input: &str) -> String {
    let trimmed = plain_spaces(nerve_compat::text::trim(input));
    let path = nerve_compat::text::nfc(&trimmed);
    let path = path.strip_prefix('@').unwrap_or(&path);
    if path == "~" {
        return home_dir().to_string_lossy().into_owned();
    }
    match path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        Some(rest) => resolve(&home_dir(), rest).to_string_lossy().into_owned(),
        None => path.to_owned(),
    }
}

/// `path.resolve(base, path)`: absolute, without `.`, `..` and trailing separators.
/// `base` must be absolute.
pub fn resolve(base: &Path, path: &str) -> PathBuf {
    let mut resolved = PathBuf::new();
    for component in base.join(path).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                resolved.pop();
            }
            other => resolved.push(other),
        }
    }
    resolved
}

/// `file://` URLs become paths; a malformed one stays as written.
fn from_file_url(path: &str) -> Option<String> {
    if !path.get(..7)?.eq_ignore_ascii_case("file://") {
        return None;
    }
    let url = nerve_net::Url::parse(path).ok()?;
    Some(url.to_file_path().ok()?.to_string_lossy().into_owned())
}

/// The file a path argument names, relative to `cwd`.
pub fn resolve_tool_path(cwd: &Path, input: &str) -> PathBuf {
    let expanded = expand_input(input);
    let mut path = nerve_compat::text::trim(&expanded).to_owned();
    if let Some(native) = from_file_url(&path) {
        path = native;
    }
    if cfg!(windows) {
        path = windows_drive(&path).unwrap_or(path);
    }
    resolve(cwd, &path)
}

/// `/c/x` and `/mnt/c/x` of Git Bash and WSL name the drive `C:`.
fn windows_drive(path: &str) -> Option<String> {
    let rest = path.strip_prefix('/')?;
    let rest = rest.strip_prefix("mnt/").unwrap_or(rest);
    let mut chars = rest.chars();
    let drive = chars.next().filter(char::is_ascii_alphabetic)?;
    let rest = chars.as_str();
    let rest = match rest.strip_prefix('/') {
        Some(rest) => rest,
        None if rest.is_empty() => rest,
        None => return None,
    };
    Some(format!("{}:/{rest}", drive.to_ascii_uppercase()))
}

/// `realpathSync`, without the verbatim prefix Windows adds.
fn realpath(path: &Path) -> std::io::Result<PathBuf> {
    let real = std::fs::canonicalize(path)?;
    if cfg!(windows)
        && let Some(plain) = real.to_str().and_then(|p| p.strip_prefix(r"\\?\"))
        && !plain.starts_with("UNC\\")
    {
        return Ok(PathBuf::from(plain));
    }
    Ok(real)
}

/// The real path of the deepest existing ancestor, with the missing tail appended.
pub fn existing_realpath(path: &Path) -> std::io::Result<PathBuf> {
    let mut missing = Vec::new();
    let mut current = path;
    loop {
        match realpath(current) {
            Ok(mut real) => {
                real.extend(missing.iter().rev());
                return Ok(real);
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
            {
                let (Some(parent), Some(name)) = (current.parent(), current.file_name()) else {
                    return Err(error);
                };
                missing.push(name);
                current = parent;
            }
            Err(error) => return Err(error),
        }
    }
}
