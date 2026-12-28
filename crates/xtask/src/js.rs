//! `xtask js [build|check|test] [--out DIR]`: the JavaScript that ships with the
//! server. `build` stages the server package without the binary, into
//! `target/assets` by default. `pnpm install` has to have run.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::run::{command, repository_root, run};

const USAGE: &str = "usage: xtask js [build|check|test] [--out DIR]";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The JavaScript packages that carry the workspace version.
pub const MANIFESTS: [&str; 8] = [
    "crates/nerve-extensions/js/package.json",
    "crates/nerve-pi/sidecar/package.json",
    "crates/nerve-tools/compat/package.json",
    "packages/extension-api/package.json",
    "packages/extension-sdk/package.json",
    "packages/launcher/package.json",
    "package.json",
    "website/package.json",
];
/// What `build` owns below the output folder and therefore replaces.
const BUILT: [&str; 5] = [
    "pi-sidecar",
    "migrator",
    "sandbox",
    "skills",
    "manifest.json",
];

pub fn run_js(args: &[String]) -> Result<(), String> {
    let mut action = "build";
    let mut out = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "build" | "check" | "test" => action = arg,
            "--out" => out = Some(PathBuf::from(args.next().ok_or(USAGE)?)),
            _ => return Err(USAGE.to_owned()),
        }
    }
    match action {
        "check" => check(),
        "test" => test(),
        _ => build(&out.unwrap_or_else(assets_dir)),
    }
}

pub fn assets_dir() -> PathBuf {
    repository_root().join("target/assets")
}

/// Brings `out` up to date. Servers of other agents may be running on it, so the
/// build happens beside it and only what differs is replaced.
pub fn build(out: &Path) -> Result<(), String> {
    let out = std::path::absolute(out).map_err(|e| e.to_string())?;
    let failed = |e: std::io::Error| format!("{}: {e}", out.display());
    fs::create_dir_all(&out).map_err(failed)?;
    let target = repository_root().join("target");
    fs::create_dir_all(&target).map_err(failed)?;
    // One build at a time in a checkout; the lock ends with this function.
    let lock = fs::File::create(target.join("js-build.lock")).map_err(failed)?;
    lock.lock().map_err(failed)?;
    let mut staging = out.clone().into_os_string();
    staging.push(".staging");
    let staging = PathBuf::from(staging);
    remove(&staging)?;
    stage(&staging)?;
    for name in BUILT {
        replace(&staging.join(name), &out.join(name))?;
    }
    remove(&staging)?;
    println!("assets: {}", out.display());
    Ok(())
}

fn remove(path: &Path) -> Result<(), String> {
    let removed = if path.is_dir() {
        fs::remove_dir_all(path)
    } else if path.exists() {
        fs::remove_file(path)
    } else {
        Ok(())
    };
    removed.map_err(|e| format!("{}: {e}", path.display()))
}

/// Moves `new` to `old` unless they are the same.
fn replace(new: &Path, old: &Path) -> Result<(), String> {
    if same(new, old)? {
        return Ok(());
    }
    remove(old)?;
    fs::rename(new, old).map_err(|e| format!("{}: {e}", old.display()))
}

fn same(a: &Path, b: &Path) -> Result<bool, String> {
    if !a.is_dir() || !b.is_dir() {
        return Ok(matches!((fs::read(a), fs::read(b)), (Ok(a), Ok(b)) if a == b));
    }
    let files = |root: &Path| {
        let mut files = Vec::new();
        list_files(root, root, &mut files)?;
        files.sort();
        Ok::<_, String>(files)
    };
    let names = files(a)?;
    Ok(names == files(b)?
        && names
            .iter()
            .all(|name| matches!((fs::read(a.join(name)), fs::read(b.join(name))), (Ok(a), Ok(b)) if a == b)))
}

/// A complete build in an empty folder.
fn stage(out: &Path) -> Result<(), String> {
    let root = repository_root();
    let mut sidecar = command("node");
    sidecar
        .arg(root.join("crates/nerve-pi/sidecar/build.mjs"))
        .arg(out.join("pi-sidecar"));
    run(sidecar)?;
    // Both bundles are checked in, so they need no build.
    copy_tree(
        &root.join("crates/nerve-storage/migrator/dist"),
        &out.join("migrator"),
    )?;
    copy_file(
        &root.join("crates/nerve-tools/assets/compat.bundle.js"),
        &out.join("sandbox/compat.bundle.js"),
    )?;
    let mut libraries = command("node");
    libraries
        .arg(root.join("crates/nerve-extensions/js/libraries.mjs"))
        .arg(out.join("sandbox/libraries"));
    run(libraries)?;
    build_skills(&root, &out.join("skills"))?;
    write_manifest(out)
}

/// The built-in skills with the reference files that only a build can write: the
/// version, the schemas of the configuration files and the extension API.
fn build_skills(root: &Path, out: &Path) -> Result<(), String> {
    copy_tree(&root.join("assets/skills"), out)?;
    let skill = out.join("configure-nerve");
    // The extension scripts install the SDK that matches this Nerve.
    let version = skill.join("reference/extensions/scripts/nerve-version.json");
    fs::write(&version, format!("{}\n", json!({ "version": VERSION })))
        .map_err(|e| format!("{}: {e}", version.display()))?;
    copy_api_declarations(root, &skill.join("reference/extensions/api/extension-api"))
}

/// The public `.d.ts` files of the extension API, which the agent reads as the reference.
fn copy_api_declarations(root: &Path, out: &Path) -> Result<(), String> {
    let mut api = command("pnpm");
    api.args(["--filter", "@nervekit/extension-api", "run", "build"]);
    run(api)?;
    let built = root.join("packages/extension-api/dist");
    let mut files = Vec::new();
    list_files(&built, &built, &mut files)?;
    // `host` and what only it exports are for the host, not for authors.
    for file in files.iter().filter(|file| file.ends_with(".d.ts")) {
        if !["host.d.ts", "data.d.ts", "options.d.ts"].contains(&file.as_str()) {
            copy_file(&built.join(file), &out.join(file))?;
        }
    }
    Ok(())
}

/// `manifest.json`: the version and every file of the folder but itself.
pub fn write_manifest(root: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    list_files(root, root, &mut files)?;
    files.retain(|file| file != "manifest.json");
    files.sort();
    let text = serde_json::to_string_pretty(&json!({ "version": VERSION, "files": files }))
        .map_err(|e| e.to_string())?;
    fs::write(root.join("manifest.json"), format!("{text}\n")).map_err(|e| e.to_string())
}

fn list_files(root: &Path, directory: &Path, into: &mut Vec<String>) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("{}: {e}", directory.display());
    for entry in fs::read_dir(directory).map_err(failed)? {
        let path = entry.map_err(failed)?.path();
        if path.is_dir() {
            list_files(root, &path, into)?;
        } else if let Ok(relative) = path.strip_prefix(root) {
            into.push(relative.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

pub fn copy_file(from: &Path, to: &Path) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("{} to {}: {e}", from.display(), to.display());
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(failed)?;
    }
    fs::copy(from, to).map(drop).map_err(failed)
}

pub fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("{}: {e}", from.display());
    fs::create_dir_all(to).map_err(failed)?;
    for entry in fs::read_dir(from).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            copy_file(&entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Type check of the sidecar; the other JavaScript is plain or frozen.
fn check() -> Result<(), String> {
    let mut check = command("pnpm");
    check.args(["--filter", "@nervekit/pi-sidecar", "run", "check"]);
    run(check)
}

fn test() -> Result<(), String> {
    for package in ["@nervekit/pi-sidecar", "@nervekit/launcher"] {
        let mut test = command("pnpm");
        test.args(["--filter", package, "run", "test"]);
        run(test)?;
    }
    // The migrator is tested with the home it migrates: `xtask test nerve-storage`.
    Ok(())
}

#[cfg(test)]
#[path = "tests/js.rs"]
mod tests;
