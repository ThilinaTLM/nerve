//! `xtask js [build|check|test] [--out DIR]`: the JavaScript that ships with the
//! server. `build` stages the server package without the binary, into
//! `target/assets` by default (the layout is in the migration's
//! `interfaces.md`). `pnpm install` has to have run.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::run::{command, repository_root, run};

const USAGE: &str = "usage: xtask js [build|check|test] [--out DIR]";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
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

/// Replaces what an earlier build left in `out` and writes the manifest.
pub fn build(out: &Path) -> Result<(), String> {
    let out = std::path::absolute(out).map_err(|e| e.to_string())?;
    fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    for name in BUILT {
        let path = out.join(name);
        let removed = if path.is_dir() {
            fs::remove_dir_all(&path)
        } else if path.exists() {
            fs::remove_file(&path)
        } else {
            Ok(())
        };
        removed.map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let root = repository_root();
    let mut sidecar = command("node");
    sidecar
        .arg(root.join("js/pi-sidecar/build.mjs"))
        .arg(out.join("pi-sidecar"));
    run(sidecar)?;
    // Both bundles are checked in, so they need no build.
    copy_tree(&root.join("js/migrator/dist"), &out.join("migrator"))?;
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
    write_manifest(&out)?;
    println!("assets: {}", out.display());
    Ok(())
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
    let built = root.join("js/extension-api/dist");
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
