//! The folder picker: places, drives, directory listings and new folders.

use nerve_compat::path::RealPath as _;
use std::path::{Path, PathBuf};

use nerve_contracts::{
    FilesystemDirectoriesCreateResult, FilesystemDirectoriesListResult,
    FilesystemLocationsGetResult,
};
use serde_json::{Value, json};

use super::{blocking, fs_failed, resolve, shaped};
use crate::ServiceError;

/// Dot names, the standard hidden home directories and Windows' hidden root
/// directories. Hidden attributes and flags are not read.
pub fn is_hidden_directory(path: &Path, platform: &str, home: &Path) -> bool {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    if name.starts_with('.') {
        return true;
    }
    if platform == "macos" {
        return path == home.join("Library");
    }
    if platform != "windows" {
        return false;
    }
    let lower = |path: &Path| path.to_string_lossy().to_lowercase();
    if lower(path) == lower(&home.join("AppData")) {
        return true;
    }
    path.parent()
        .is_some_and(|parent| parent.parent().is_none())
        && ["$recycle.bin", "system volume information", "recovery"]
            .contains(&name.to_lowercase().as_str())
}

fn home() -> PathBuf {
    std::env::home_dir()
        .filter(|home| !home.as_os_str().is_empty())
        .unwrap_or_else(std::env::temp_dir)
}

fn names(path: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .collect();
    names.sort_by(|a, b| nerve_compat::order::compare_code_units(a, b));
    names
}

fn locations(home: &Path, platform: &str) -> Value {
    let mut places = Vec::new();
    let place = |id: &str, label: &str, path: &Path| json!({ "id": id, "label": label, "path": path.to_string_lossy() });
    if home.is_dir() {
        places.push(place("home", "Home", home));
    }
    for (id, label) in [
        ("desktop", "Desktop"),
        ("documents", "Documents"),
        ("downloads", "Downloads"),
    ] {
        let path = home.join(label);
        if path.is_dir() {
            places.push(place(id, label, &path));
        }
    }
    if let Some(path) = ["Projects", "projects", "code", "src", "dev"]
        .iter()
        .map(|name| home.join(name))
        .find(|path| path.is_dir())
    {
        places.push(place("projects", "Projects", &path));
    }

    let location =
        |kind: &str, label: &str, path: &str| json!({ "kind": kind, "label": label, "path": path });
    let mut locations = Vec::new();
    if platform == "windows" {
        for letter in 'A'..='Z' {
            let path = format!("{letter}:\\");
            if Path::new(&path).is_dir() {
                locations.push(location("drive", &format!("{letter}:"), &path));
            }
        }
    } else {
        let mut root_label = if platform == "macos" {
            "Macintosh HD".to_string()
        } else {
            "Computer".to_string()
        };
        let mut others = Vec::new();
        if platform == "macos" {
            let canonical = |path: &Path| path.realpath().unwrap_or_else(|_| path.into());
            let root = canonical(Path::new("/"));
            for name in names(Path::new("/Volumes")) {
                let path = Path::new("/Volumes").join(&name);
                if !path.is_dir() {
                    continue;
                }
                if canonical(&path) == root {
                    root_label = name;
                    continue;
                }
                others.push(location("volume", &name, &path.to_string_lossy()));
            }
        } else if platform == "linux" {
            let username = std::env::var("USER").unwrap_or_default();
            for parent in [
                format!("/media/{username}"),
                format!("/run/media/{username}"),
            ] {
                for name in names(Path::new(&parent)) {
                    let path = Path::new(&parent).join(&name);
                    if path.is_dir() {
                        others.push(location("removable", &name, &path.to_string_lossy()));
                    }
                }
            }
        }
        locations.push(location("root", &root_label, "/"));
        locations.append(&mut others);
    }
    json!({
        "platform": match platform {
            "linux" => "linux",
            "macos" => "darwin",
            "windows" => "win32",
            _ => "other",
        },
        "separator": if platform == "windows" { "\\" } else { "/" },
        "home": home.to_string_lossy(),
        "caseInsensitive": platform == "windows" || platform == "macos",
        "places": places,
        "locations": locations,
    })
}

pub async fn filesystem_locations() -> Result<FilesystemLocationsGetResult, ServiceError> {
    blocking(|| shaped(locations(&home(), std::env::consts::OS))).await
}

pub fn validate_directory_name(name: &str, platform: &str) -> Result<(), ServiceError> {
    let reserved_on_windows = || {
        let stem = name.split('.').next().unwrap_or_default().to_lowercase();
        let numbered = |prefix: &str| {
            stem.strip_prefix(prefix).is_some_and(|rest| {
                matches!(
                    rest,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        };
        name.contains(['<', '>', ':', '"', '|', '?', '*'])
            || name.chars().any(|c| (c as u32) < 32)
            || name.ends_with(['.', ' '])
            || ["con", "prn", "aux", "nul"].contains(&stem.as_str())
            || numbered("com")
            || numbered("lpt")
    };
    let invalid = matches!(name, "" | "." | "..")
        || name.contains(['/', '\\', '\0'])
        || (platform == "windows" && reserved_on_windows());
    if invalid {
        return Err(ServiceError::new(
            422,
            "INVALID_DIRECTORY_NAME",
            "Invalid folder name.",
        ));
    }
    Ok(())
}

pub async fn create_directory(
    parent: String,
    name: String,
) -> Result<FilesystemDirectoriesCreateResult, ServiceError> {
    validate_directory_name(&name, std::env::consts::OS)?;
    let invalid_parent =
        |message: &str| ServiceError::new(422, "INVALID_DIRECTORY_PARENT", message);
    if !Path::new(&parent).is_absolute() || parent.contains('\0') {
        return Err(invalid_parent("Parent must be an absolute directory path."));
    }
    blocking(move || {
        let path = resolve(Path::new(&parent), &name);
        let failed = |syscall: &'static str, path: &Path, error: std::io::Error| {
            use std::io::ErrorKind;
            let (status, code, message) = match error.kind() {
                ErrorKind::AlreadyExists => (
                    409,
                    "DIRECTORY_EXISTS",
                    "A file or folder with that name already exists.",
                ),
                ErrorKind::NotFound | ErrorKind::NotADirectory => (
                    404,
                    "DIRECTORY_PARENT_NOT_FOUND",
                    "Parent directory does not exist.",
                ),
                ErrorKind::PermissionDenied => (
                    403,
                    "DIRECTORY_CREATE_DENIED",
                    "Cannot create a folder here.",
                ),
                _ => return fs_failed(syscall, path)(error),
            };
            ServiceError::new(status, code, message)
        };
        let info = std::fs::metadata(&parent)
            .map_err(|error| failed("stat", Path::new(&parent), error))?;
        if !info.is_dir() {
            return Err(invalid_parent("Parent must be a directory."));
        }
        // Not recursive, so an existing target, also a link, is refused.
        std::fs::create_dir(&path).map_err(|error| failed("mkdir", &path, error))?;
        shaped(json!({ "path": path.to_string_lossy() }))
    })
    .await
}

fn signals(directory: &Path) -> Vec<&'static str> {
    let any = |names: &[&str]| names.iter().any(|name| directory.join(name).exists());
    [
        ("git", any(&[".git"])),
        ("package", any(&["package.json"])),
        (
            "workspace",
            any(&[
                "pnpm-workspace.yaml",
                "lerna.json",
                "nx.json",
                "turbo.json",
                "yarn.lock",
            ]),
        ),
        (
            "python",
            any(&["pyproject.toml", "requirements.txt", "setup.py"]),
        ),
        ("rust", any(&["Cargo.toml"])),
        ("go", any(&["go.mod"])),
    ]
    .into_iter()
    .filter_map(|(signal, found)| found.then_some(signal))
    .collect()
}

/// The folders of a directory, the home directory by default.
pub async fn directory_listing(
    path: Option<String>,
    show_hidden: bool,
) -> Result<FilesystemDirectoriesListResult, ServiceError> {
    blocking(move || {
        let home = home();
        let platform = std::env::consts::OS;
        let requested = path
            .as_deref()
            .map(nerve_compat::text::trim)
            .filter(|path| !path.is_empty())
            .map_or_else(|| home.to_string_lossy().into_owned(), str::to_string);
        let cwd = std::env::current_dir().map_err(|e| ServiceError::internal(e.to_string()))?;
        let target = resolve(&cwd, &requested);
        let shown = target.to_string_lossy().into_owned();
        let info = std::fs::metadata(&target).map_err(fs_failed("stat", &target))?;
        if !info.is_dir() {
            return Err(ServiceError::internal(format!(
                "{shown} is not a directory."
            )));
        }
        let mut entries: Vec<(String, PathBuf)> = Vec::new();
        for entry in std::fs::read_dir(&target).map_err(fs_failed("scandir", &target))? {
            let entry = entry.map_err(fs_failed("scandir", &target))?;
            // A link to a directory is not one here.
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                let name = entry.file_name().to_string_lossy().into_owned();
                entries.push((name, entry.path()));
            }
        }
        entries.retain(|(_, path)| show_hidden || !is_hidden_directory(path, platform, &home));
        entries.sort_by(|a, b| nerve_compat::order::locale_compare(&a.0, &b.0));
        let entries: Vec<Value> = entries
            .into_iter()
            .map(|(name, path)| {
                json!({
                    "name": name,
                    "path": path.to_string_lossy(),
                    "kind": "directory",
                    "hidden": is_hidden_directory(&path, platform, &home),
                    "signals": signals(&path),
                })
            })
            .collect();
        let mut result = json!({
            "path": shown,
            "signals": signals(&target),
            "entries": entries,
        });
        if let Some(parent) = target.parent() {
            result["parent"] = parent.to_string_lossy().into();
        }
        shaped(result)
    })
    .await
}

#[cfg(test)]
#[path = "tests/browser.rs"]
mod tests;
