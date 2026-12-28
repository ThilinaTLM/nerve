//! Telling a fresh home from a Nerve home and from foreign data, from the root listing and
//! the manifest alone.

use std::fs;
use std::io;
use std::path::Path;

use super::{AdmissionKind, Manifest};
use crate::files::path_exists;

/// Entries the server itself may create before the first migration: the lease file and boot
/// diagnostics. A home holding only these is still fresh.
const BOOT_ONLY_ENTRIES: [&str; 3] = ["daemon.json", "logs", "crashes"];
const ROOT_TEMPORARY_TARGETS: [&str; 2] = ["daemon.json", "manifest.json"];
const SECRET_TEMPORARY_TARGETS: [&str; 2] = ["daemon-token", "devices.json"];
/// What Finder and Explorer write into a folder that was only looked at.
const DESKTOP_FILES: [&str; 3] = [".DS_Store", "desktop.ini", "Thumbs.db"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HomeInspection {
    Missing,
    Empty,
    Current(Manifest),
    Unsupported { kind: AdmissionKind, reason: String },
}

/// Opens nothing but the root listing and the manifest: no side effects on a foreign home.
pub fn inspect_home(home: &Path) -> io::Result<HomeInspection> {
    if !path_exists(home)? {
        return Ok(HomeInspection::Missing);
    }
    let manifest = home.join("manifest.json");
    let unsupported = |kind, reason: &str| {
        Ok(HomeInspection::Unsupported {
            kind,
            reason: reason.to_owned(),
        })
    };
    if !path_exists(&manifest)? {
        if is_fresh_home(home)? {
            return Ok(HomeInspection::Empty);
        }
        return unsupported(
            AdmissionKind::LayoutUnrecognized,
            "NERVE_HOME is non-empty and has no nerve-home manifest.json. This version does not import older storage layouts; preserve the directory and use an empty NERVE_HOME.",
        );
    }
    let value = fs::read(&manifest).ok().and_then(|bytes| {
        serde_json::from_str::<serde_json::Value>(&nerve_compat::text::decode_utf8(&bytes)).ok()
    });
    let Some(value) = value else {
        return unsupported(
            AdmissionKind::ManifestInvalid,
            "The Nerve home manifest.json is unreadable or invalid JSON.",
        );
    };
    match Manifest::parse(&value) {
        Some(manifest) => Ok(HomeInspection::Current(manifest)),
        None => unsupported(
            AdmissionKind::ManifestInvalid,
            "The Nerve home manifest is not nerve-home with a supported manifest version (1 or 2).",
        ),
    }
}

/// Missing, or holding only what the server writes before the first migration.
pub fn is_fresh_home(home: &Path) -> io::Result<bool> {
    let entries = match fs::read_dir(home) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(true),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            return Ok(false);
        };
        if BOOT_ONLY_ENTRIES.contains(&name.as_str()) {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_file() && is_desktop_file(&name) {
            continue;
        }
        if kind.is_file() && is_temporary_of(&name, &ROOT_TEMPORARY_TARGETS) {
            continue;
        }
        if name == "secrets" && kind.is_dir() && holds_only_boot_secrets(&entry.path())? {
            continue;
        }
        return Ok(false);
    }
    Ok(true)
}

fn holds_only_boot_secrets(secrets: &Path) -> io::Result<bool> {
    for entry in fs::read_dir(secrets)? {
        let Ok(name) = entry?.file_name().into_string() else {
            return Ok(false);
        };
        let allowed = name == "daemon-token"
            || is_desktop_file(&name)
            || name.starts_with("devices.json")
            || is_temporary_of(&name, &SECRET_TEMPORARY_TARGETS);
        if !allowed {
            return Ok(false);
        }
    }
    Ok(true)
}

fn is_desktop_file(name: &str) -> bool {
    DESKTOP_FILES
        .iter()
        .any(|file| name.eq_ignore_ascii_case(file))
}

/// Is `name` an atomic-write temp file, `.<target>.<pid>.<ms>.<counter>.<8 hex>.tmp`?
fn is_temporary_of(name: &str, targets: &[&str]) -> bool {
    let Some(rest) = name
        .strip_prefix('.')
        .and_then(|name| name.strip_suffix(".tmp"))
    else {
        return false;
    };
    let mut parts = rest.rsplitn(5, '.');
    let random = parts.next().unwrap_or_default();
    let numbers = [parts.next(), parts.next(), parts.next()];
    let target = parts.next();
    random.len() == 8
        && random
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        && numbers.iter().all(|part| {
            part.is_some_and(|part| {
                !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())
            })
        })
        && target.is_some_and(|target| targets.contains(&target))
}

#[cfg(test)]
#[path = "tests/layout.rs"]
mod tests;
