//! `xtask clean-agents [--below GB] [--stale-hours N] [--dry-run]`: frees disk
//! in `target/agents` when the disk runs low. It first removes `incremental`
//! folders, then, if that is not enough, whole profile folders that no build
//! has written for a while. A folder that Cargo has locked is left alone, and
//! nothing outside `target/agents` is touched: symbolic links are not followed.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use crate::run::repository_root;

const USAGE: &str = "usage: xtask clean-agents [--below GB] [--stale-hours N] [--dry-run]";
/// The files Cargo locks while it uses a profile folder.
const LOCKS: [&str; 3] = [".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"];
const GB: u64 = 1_000_000_000;

#[derive(Debug, PartialEq)]
struct Options {
    below: u64,
    stale: Duration,
    dry_run: bool,
}

pub fn run_clean(args: &[String]) -> Result<(), String> {
    let options = parse(args)?;
    let root = repository_root().join("target/agents");
    if !is_folder(&root) {
        println!("{} does not exist", root.display());
        return Ok(());
    }
    clean(&root, &options, &mut || free_bytes(&root))
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        below: 150 * GB,
        stale: Duration::from_secs(24 * 3600),
        dry_run: false,
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut number = || {
            args.next()
                .and_then(|value| value.parse::<u64>().ok())
                .ok_or(USAGE)
        };
        match arg.as_str() {
            "--below" => options.below = number()?.saturating_mul(GB),
            "--stale-hours" => {
                options.stale = Duration::from_secs(number()?.saturating_mul(3600));
            }
            "--dry-run" => options.dry_run = true,
            _ => return Err(USAGE.to_owned()),
        }
    }
    Ok(options)
}

fn clean(
    root: &Path,
    options: &Options,
    free: &mut dyn FnMut() -> Result<u64, String>,
) -> Result<(), String> {
    let before = free()?;
    if before >= options.below {
        println!(
            "{} GB free, not below {} GB: nothing to do",
            before / GB,
            options.below / GB
        );
        return Ok(());
    }
    let profiles = profiles(root);
    for profile in &profiles {
        remove(&profile.join("incremental"), profile, options.dry_run)?;
    }
    // A dry run frees nothing, so it lists what both steps would remove.
    if options.dry_run || free()? < options.below {
        let now = SystemTime::now();
        for profile in &profiles {
            let age = now.duration_since(newest(profile)).unwrap_or_default();
            if age >= options.stale {
                remove(profile, profile, options.dry_run)?;
            }
        }
    }
    let after = free()?;
    println!("{} GB free, {} GB before", after / GB, before / GB);
    if after < options.below && !options.dry_run {
        println!(
            "Still below {} GB: the rest is in use or was built within {} hours.",
            options.below / GB,
            options.stale.as_secs() / 3600
        );
    }
    Ok(())
}

/// A folder itself, not a link to one.
fn is_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

fn folders(path: &Path) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = fs::read_dir(path)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| is_folder(path))
        .collect();
    folders.sort();
    folders
}

/// Profile folders: `<agent>/<profile>` and `<agent>/<target>/<profile>`.
fn profiles(root: &Path) -> Vec<PathBuf> {
    let locked = |path: &Path| LOCKS.iter().any(|lock| path.join(lock).exists());
    let mut found = Vec::new();
    for agent in folders(root) {
        for child in folders(&agent) {
            if locked(&child) {
                found.push(child);
            } else {
                found.extend(folders(&child).into_iter().filter(|path| locked(path)));
            }
        }
    }
    found
}

/// When anything below the folder was last written.
fn newest(path: &Path) -> SystemTime {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return SystemTime::UNIX_EPOCH;
    };
    let own = meta.modified().unwrap_or_else(|_| SystemTime::now());
    if !meta.is_dir() {
        return own;
    }
    fs::read_dir(path)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| newest(&entry.path()))
        .fold(own, SystemTime::max)
}

/// Removes `path`, holding the profile's Cargo locks so that no build starts
/// meanwhile. A locked profile is skipped.
fn remove(path: &Path, profile: &Path, dry_run: bool) -> Result<(), String> {
    if !is_folder(path) {
        return Ok(());
    }
    let mut held = Vec::new();
    for name in LOCKS {
        let Ok(file) = File::open(profile.join(name)) else {
            continue;
        };
        if file.try_lock().is_err() {
            println!("in use, kept: {}", path.display());
            return Ok(());
        }
        held.push(file);
    }
    if dry_run {
        println!("would remove: {}", path.display());
        return Ok(());
    }
    println!("removing: {}", path.display());
    fs::remove_dir_all(path).map_err(|error| format!("{}: {error}", path.display()))
}

/// Free space for this user on the disk of `path`, from POSIX `df`.
fn free_bytes(path: &Path) -> Result<u64, String> {
    let output = Command::new("df")
        .arg("-Pk")
        .arg(path)
        .output()
        .map_err(|error| format!("cannot run df: {error}"))?;
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .last()
        .and_then(|line| line.split_whitespace().nth(3))
        .and_then(|blocks| blocks.parse::<u64>().ok())
        .map(|blocks| blocks * 1024)
        .ok_or_else(|| format!("cannot read the free space from df: {text}"))
}

#[cfg(test)]
#[path = "tests/clean_agents.rs"]
mod tests;
