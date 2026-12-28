//! The files of a release: the npm tarballs, which Publish uploads and Promote
//! moves between tags, and the Android app. Release: Cut attaches them all to the
//! draft GitHub release.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::plain_version;
use crate::pack::{LAUNCHERS, TRIPLES, WEB_TRIPLES};

const CHECKSUMS: &str = "SHA256SUMS";

pub struct Package {
    pub name: String,
    pub tarball: String,
}

/// Every package in publish order: the platform packages, then the launchers
/// that pin them, then the extension packages (the SDK last, it pins the
/// API).
pub fn release_packages(version: &str) -> Vec<Package> {
    let server = TRIPLES.map(|triple| format!("server-{triple}"));
    let gpui = TRIPLES.map(|triple| format!("gpui-{triple}"));
    let web = WEB_TRIPLES.map(|triple| format!("web-{triple}"));
    server
        .into_iter()
        .chain(gpui)
        .chain(web)
        .chain(LAUNCHERS.map(str::to_owned))
        .chain(["extension-api", "extension-sdk"].map(str::to_owned))
        .map(|name| Package {
            tarball: format!("nervekit-{name}-{version}.tgz"),
            name: format!("@nervekit/{name}"),
        })
        .collect()
}

/// The Android app, which is on GitHub only.
pub fn apk(version: &str) -> String {
    format!("nerve-android-{version}.apk")
}

/// Every file `SHA256SUMS` covers, sorted.
fn release_files(version: &str) -> Vec<String> {
    let mut files: Vec<String> = release_packages(version)
        .into_iter()
        .map(|package| package.tarball)
        .chain([apk(version)])
        .collect();
    files.sort_unstable();
    files
}

/// The dist-tag to publish `version` under: `tag`, unless that would move it
/// back from `current` (a fix on an older line). Then `staging-X.Y` or
/// `stable-X.Y`; Promote moves `latest` back on purpose.
pub fn publish_dist_tag(version: &str, tag: &str, current: &str) -> Result<String, String> {
    let next = plain_version(version)?;
    if current.is_empty() || next >= plain_version(current)? {
        return Ok(tag.to_owned());
    }
    let channel = match tag {
        "next" => "staging",
        "latest" => "stable",
        other => other,
    };
    Ok(format!("{channel}-{}.{}", next[0], next[1]))
}

fn sha256(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Fails unless `folder` holds exactly the release files, and `SHA256SUMS`
/// when `with_checksums`.
fn check_inventory(folder: &Path, files: &[String], with_checksums: bool) -> Result<(), String> {
    let mut found: Vec<String> = fs::read_dir(folder)
        .map_err(|e| format!("{}: {e}", folder.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| with_checksums || name != CHECKSUMS)
        .collect();
    let mut wanted: Vec<&str> = files.iter().map(String::as_str).collect();
    if with_checksums {
        wanted.push(CHECKSUMS);
    }
    let missing: Vec<&str> = wanted
        .iter()
        .filter(|file| !found.iter().any(|f| f == *file))
        .copied()
        .collect();
    found.retain(|file| !wanted.contains(&file.as_str()));
    if missing.is_empty() && found.is_empty() {
        return Ok(());
    }
    Err(format!(
        "the release files do not match\nmissing: {}\nunexpected: {}",
        missing.join(", "),
        found.join(", ")
    ))
}

/// `sha256sum` format, sorted by filename.
pub fn write_checksums(folder: &Path, version: &str) -> Result<(), String> {
    let files = release_files(version);
    check_inventory(folder, &files, false)?;
    let mut text = String::new();
    for file in files {
        let _ = writeln!(text, "{}  {file}", sha256(&folder.join(&file))?);
    }
    fs::write(folder.join(CHECKSUMS), text).map_err(|e| e.to_string())?;
    println!("wrote {CHECKSUMS} for {version}");
    Ok(())
}

/// Exactly the release files and `SHA256SUMS`, every checksum matches and every tarball holds the package and version its name says.
pub fn verify(folder: &Path, version: &str) -> Result<(), String> {
    let files = release_files(version);
    check_inventory(folder, &files, true)?;
    let text = fs::read_to_string(folder.join(CHECKSUMS)).map_err(|e| e.to_string())?;
    let sums = parse_checksums(&text)?;
    if sums.len() != files.len() {
        return Err(format!("{CHECKSUMS} does not list exactly the files"));
    }
    for file in &files {
        if sums.get(file.as_str()) != Some(&sha256(&folder.join(file))?.as_str()) {
            return Err(format!("{file} does not match {CHECKSUMS}"));
        }
    }
    for package in release_packages(version) {
        let manifest = tarball_manifest(&folder.join(&package.tarball))?;
        if manifest["name"] != package.name.as_str() || manifest["version"] != version {
            return Err(format!(
                "{}: expected {}@{version}, found {}@{}",
                package.tarball, package.name, manifest["name"], manifest["version"]
            ));
        }
    }
    println!("verified {} files of {version}", files.len());
    Ok(())
}

pub fn parse_checksums(text: &str) -> Result<BTreeMap<&str, &str>, String> {
    let mut sums = BTreeMap::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let parsed = line
            .split_once("  ")
            .filter(|(hash, _)| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()));
        match parsed {
            Some((hash, file)) if sums.insert(file, hash).is_none() => {}
            _ => return Err(format!("malformed {CHECKSUMS} line: {line}")),
        }
    }
    Ok(sums)
}

fn tarball_manifest(path: &Path) -> Result<Value, String> {
    let output = Command::new("tar")
        .arg("-xOzf")
        .arg(path)
        .arg("package/package.json")
        .output()
        .map_err(|e| format!("tar: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "no package.json in {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    serde_json::from_slice(&output.stdout).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
#[path = "tests/packages.rs"]
mod tests;
