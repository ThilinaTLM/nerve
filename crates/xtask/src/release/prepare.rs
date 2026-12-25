//! `release prepare` bumps the version in the working tree; `release commit`
//! turns that into a commit GitHub signs, without a signing key in CI.

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use super::plain_version;
use crate::js::VERSION;
use crate::run::{cargo, command, repository_root, run};

/// The TypeScript manifests that keep the release version while `packages/`
/// exists.
const PACKAGES: [&str; 14] = [
    "extension-api",
    "ui-kit",
    "extension-sdk",
    "primitives",
    "contracts",
    "native",
    "protocol",
    "harness",
    "tools",
    "extensions",
    "conversation-core",
    "workbench-server",
    "workbench-app",
    "desktop-shell",
];
const MIGRATION_LOCK: &str =
    "packages/workbench-server/src/infrastructure/migrations/migrations.lock.json";

pub fn prepare(version: &str, dry_run: bool) -> Result<(), String> {
    if plain_version(version)? <= plain_version(VERSION)? {
        return Err(format!("{version} must be greater than {VERSION}"));
    }
    if !git(&["status", "--porcelain", "--untracked-files=normal"])?.is_empty() {
        return Err("the working tree must be clean before a release".to_owned());
    }
    check_tag_is_free(&format!("v{version}"))?;
    let root = repository_root();
    // A draft home step would be released by editing files area 03 owns.
    if fs::read_to_string(root.join(MIGRATION_LOCK)).is_ok_and(|lock| lock.contains("\"draft\"")) {
        return Err(format!(
            "{MIGRATION_LOCK} has a draft step; release it before the version"
        ));
    }
    if dry_run {
        println!("v{version} can be released from {VERSION}");
        return Ok(());
    }

    replace_once(
        &root.join("Cargo.toml"),
        &format!("\nversion = \"{VERSION}\""),
        &format!("\nversion = \"{version}\""),
    )?;
    for manifest in manifests(&root) {
        replace_once(
            &manifest,
            &format!("\"version\": \"{VERSION}\""),
            &format!("\"version\": \"{version}\""),
        )?;
    }
    // Only the workspace's own entries change in `Cargo.lock`.
    run(cargo(["update", "--workspace", "--offline"]))?;
    println!("prepared v{version}; nothing is committed");
    Ok(())
}

/// Every manifest that carries the release version.
fn manifests(root: &Path) -> Vec<std::path::PathBuf> {
    let mut paths = vec![root.join("package.json")];
    paths.extend(
        PACKAGES
            .iter()
            .map(|name| root.join("packages").join(name).join("package.json")),
    );
    paths.extend(
        fs::read_dir(root.join("js"))
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|entry| entry.path().join("package.json")),
    );
    paths.retain(|path| path.is_file());
    paths.sort();
    paths
}

fn replace_once(path: &Path, from: &str, to: &str) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !text.contains(from) {
        return Err(format!("{} is not at version {VERSION}", path.display()));
    }
    fs::write(path, text.replacen(from, to, 1)).map_err(|e| e.to_string())
}

fn git(args: &[&str]) -> Result<String, String> {
    let mut git = command("git");
    git.args(args);
    output(git)
}

fn output(mut command: Command) -> Result<String, String> {
    let done = command.output().map_err(|e| e.to_string())?;
    if !done.status.success() {
        return Err(format!(
            "{command:?}: {}",
            String::from_utf8_lossy(&done.stderr)
        ));
    }
    String::from_utf8(done.stdout).map_err(|e| e.to_string())
}

fn check_tag_is_free(tag: &str) -> Result<(), String> {
    let name = format!("refs/tags/{tag}");
    if git(&["rev-parse", "--verify", "--quiet", &name]).is_ok() {
        return Err(format!("tag {tag} already exists locally"));
    }
    let status = command("git")
        .args(["ls-remote", "--exit-code", "--tags", "origin", &name])
        .stdout(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    match status.code() {
        Some(2) => Ok(()),
        Some(0) => Err(format!("tag {tag} already exists on origin")),
        _ => Err(format!("could not check origin for tag {tag}")),
    }
}

/// The added or changed and the deleted paths of `git status --porcelain=v1 -z`.
pub fn parse_porcelain(status: &str) -> Result<(Vec<&str>, Vec<&str>), String> {
    let mut changed = Vec::new();
    let mut deleted = Vec::new();
    for entry in status.split('\0').filter(|entry| !entry.is_empty()) {
        let (state, path) = entry
            .split_at_checked(3)
            .ok_or_else(|| format!("unexpected git status entry `{entry}`"))?;
        if state.contains(['R', 'C']) {
            return Err(format!("unsupported rename or copy: {path}"));
        }
        if state.contains('D') {
            deleted.push(path);
        } else {
            changed.push(path);
        }
    }
    Ok((changed, deleted))
}

pub fn commit(branch: &str, base: &str, message: &str) -> Result<(), String> {
    let repository =
        std::env::var("GITHUB_REPOSITORY").map_err(|_| "GITHUB_REPOSITORY is unset")?;
    if git(&["rev-parse", "HEAD"])?.trim() != base {
        return Err(format!("HEAD is not the release base {base}"));
    }
    let status = git(&["status", "--porcelain=v1", "-z", "--untracked-files=all"])?;
    let (changed, deleted) = parse_porcelain(&status)?;
    if changed.is_empty() && deleted.is_empty() {
        return Err("no release changes in the working tree".to_owned());
    }
    let additions = changed
        .iter()
        .map(|path| {
            let bytes = fs::read(repository_root().join(path)).map_err(|e| e.to_string())?;
            Ok(json!({ "path": path, "contents": STANDARD.encode(bytes) }))
        })
        .collect::<Result<Vec<Value>, String>>()?;
    let deletions: Vec<Value> = deleted.iter().map(|path| json!({ "path": path })).collect();

    let mut branch_ref = command("gh");
    branch_ref
        .args(["api", &format!("repos/{repository}/git/refs")])
        .args(["-f", &format!("ref=refs/heads/{branch}")])
        .args(["-f", &format!("sha={base}"), "--silent"]);
    run(branch_ref)?;

    let request = json!({
        "query": "mutation ($input: CreateCommitOnBranchInput!) \
            { createCommitOnBranch(input: $input) { commit { oid } } }",
        "variables": { "input": {
            "branch": { "repositoryNameWithOwner": repository, "branchName": branch },
            "message": { "headline": message },
            "expectedHeadOid": base,
            "fileChanges": { "additions": additions, "deletions": deletions },
        } },
    });
    let mut graphql = command("gh")
        .args(["api", "graphql", "--input", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("gh: {e}"))?;
    if let Some(mut input) = graphql.stdin.take() {
        input
            .write_all(request.to_string().as_bytes())
            .map_err(|e| e.to_string())?;
    }
    let done = graphql.wait_with_output().map_err(|e| e.to_string())?;
    let reply: Value = serde_json::from_slice(&done.stdout).unwrap_or_default();
    let Some(sha) = reply["data"]["createCommitOnBranch"]["commit"]["oid"].as_str() else {
        return Err(format!("GitHub refused the commit: {reply}"));
    };
    println!("{sha}");
    if let Some(file) = std::env::var_os("GITHUB_OUTPUT") {
        fs::OpenOptions::new()
            .append(true)
            .open(file)
            .and_then(|mut file| writeln!(file, "sha={sha}"))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
