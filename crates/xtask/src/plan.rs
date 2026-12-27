//! What a change selects. Used by `check` and `test` with `--base`, and by CI
//! through `ci-plan`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::check::CLIENT_PACKAGES;
use crate::run::{command, repository_root};

/// Files whose change can affect anything.
const EVERYTHING: [&str; 4] = [".cargo/", ".github/", "crates/xtask/", "rust-toolchain"];
const SYSTEMS: [&str; 3] = ["ubuntu-latest", "macos-latest", "windows-latest"];
/// How the npm tarballs are made. Release: Cut builds and checks the real ones,
/// so other changes leave that slow check to the nightly run.
const PACKAGING: [&str; 4] = [
    "packages/launcher/",
    "about.",
    "crates/xtask/src/pack.rs",
    "crates/xtask/src/licenses.rs",
];
/// What the JavaScript job covers: the sidecar, the launchers and the sources of
/// the committed bundles.
const JAVASCRIPT: [&str; 5] = [
    "crates/nerve-pi/sidecar/",
    "crates/nerve-extensions/js/",
    "crates/nerve-tools/compat/",
    "packages/extension-api/",
    "packages/launcher/",
];
/// Tested on a runner of their own on Windows, which builds slowest: nothing
/// depends on them, and their tests take as long to build as all others.
const SERVER_CRATES: [&str; 2] = ["nerve-server", "nerve-workspace"];
const WEB_CRATES: [&str; 2] = ["nerve-web", "nerve-web-serve"];

#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// Format, Clippy and policies of the backend.
    pub rust: bool,
    /// The GPUI and client crates.
    pub desktop: bool,
    /// The browser build.
    pub web: bool,
    /// The sidecar, the launchers and the committed bundles.
    pub js: bool,
    /// The published extension packages.
    pub packages: bool,
    pub website: bool,
    /// The npm tarballs: how they are built changed.
    pub package: bool,
    /// Crates to test: the changed ones and everything that depends on them.
    pub crates: BTreeSet<String>,
}

impl Plan {
    pub fn everything(graph: &Graph) -> Self {
        Plan {
            rust: true,
            desktop: true,
            web: true,
            js: true,
            packages: true,
            website: true,
            package: true,
            crates: graph.keys().cloned().collect(),
        }
    }
}

/// Crate name to the workspace crates it depends on directly.
pub type Graph = BTreeMap<String, BTreeSet<String>>;

pub fn plan(paths: &[String], graph: &Graph) -> Plan {
    let mut plan = Plan::default();
    let mut changed = BTreeSet::new();
    let package = paths
        .iter()
        .any(|path| PACKAGING.iter().any(|prefix| path.starts_with(prefix)));
    for path in paths {
        let path = path.as_str();
        if matches!(path, "Cargo.toml" | "Cargo.lock")
            || EVERYTHING.iter().any(|prefix| path.starts_with(prefix))
        {
            return Plan {
                package,
                ..Plan::everything(graph)
            };
        }
        plan.js |= JAVASCRIPT.iter().any(|folder| path.starts_with(folder));
        if let Some(rest) = path.strip_prefix("crates/") {
            let name = rest.split('/').next().unwrap_or_default();
            if graph.contains_key(name) {
                changed.insert(name.to_owned());
            }
        } else if path.starts_with("assets/") {
            // Shipped files that several crates compile in.
            changed.extend(graph.keys().cloned());
        } else if path.starts_with("packages/extension-") {
            plan.packages = true;
            // The built-in extensions are written against the same API.
            changed.insert("nerve-extensions".to_owned());
        } else if path.starts_with("website/") {
            plan.website = true;
        } else if matches!(
            path,
            "package.json" | "pnpm-lock.yaml" | "pnpm-workspace.yaml" | "tsconfig.base.json"
        ) {
            plan.js = true;
            plan.packages = true;
            plan.website = true;
        }
    }
    plan.package = package;
    plan.crates = with_dependents(changed, graph);
    for name in &plan.crates {
        if CLIENT_PACKAGES.contains(&name.as_str()) {
            plan.desktop = true;
        } else {
            plan.rust = true;
        }
        plan.web |= WEB_CRATES.contains(&name.as_str());
    }
    plan
}

fn with_dependents(mut crates: BTreeSet<String>, graph: &Graph) -> BTreeSet<String> {
    loop {
        let more: Vec<String> = graph
            .iter()
            .filter(|(name, needs)| !crates.contains(*name) && !needs.is_disjoint(&crates))
            .map(|(name, _)| name.clone())
            .collect();
        if more.is_empty() {
            return crates;
        }
        crates.extend(more);
    }
}

/// The workspace crates and their edges, without development dependencies.
pub fn graph() -> Result<Graph, String> {
    let mut metadata = crate::run::cargo(["metadata", "--format-version", "1", "--no-deps"]);
    let output = metadata
        .output()
        .map_err(|e| format!("cannot run cargo metadata: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let metadata: Value = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    graph_of(&metadata)
}

fn graph_of(metadata: &Value) -> Result<Graph, String> {
    let packages = metadata["packages"]
        .as_array()
        .ok_or("cargo metadata has no packages")?;
    let names: BTreeSet<&str> = packages.iter().filter_map(|p| p["name"].as_str()).collect();
    Ok(packages
        .iter()
        .filter_map(|package| {
            let needs = package["dependencies"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|d| d["kind"] != "dev")
                .filter_map(|d| d["name"].as_str())
                .filter(|name| names.contains(name))
                .map(str::to_owned)
                .collect();
            Some((package["name"].as_str()?.to_owned(), needs))
        })
        .collect())
}

/// Files changed since the merge base with `base`, and the uncommitted ones.
pub fn changed_paths(base: &str) -> Result<Vec<String>, String> {
    let merge_base = git(&["merge-base", base, "HEAD"])?;
    let mut paths: BTreeSet<String> = git(&["diff", "--name-only", merge_base.trim()])?
        .lines()
        .map(str::to_owned)
        .collect();
    paths.extend(
        git(&["ls-files", "--others", "--exclude-standard"])?
            .lines()
            .map(str::to_owned),
    );
    Ok(paths.into_iter().collect())
}

pub fn git(args: &[&str]) -> Result<String, String> {
    let output = command("git")
        .current_dir(repository_root())
        .args(args)
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// `xtask ci-plan [--base REV] [--no-macos]`: `name=value` lines for `$GITHUB_OUTPUT`.
/// Without a base, or when the base is unknown, everything is selected.
/// `--no-macos` is for pull requests: those runners are scarce.
pub fn run_ci_plan(args: &[String]) -> Result<(), String> {
    let (mut base, mut systems) = (None, SYSTEMS.to_vec());
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match (arg.as_str(), args.as_slice()) {
            ("--base", [rev, ..]) => {
                base = Some(rev);
                args.next();
            }
            ("--no-macos", _) => systems.retain(|system| !system.starts_with("macos")),
            _ => return Err("usage: xtask ci-plan [--base REV] [--no-macos]".to_owned()),
        }
    }
    let graph = graph()?;
    let plan = match base.map(|base| changed_paths(base)) {
        Some(Ok(paths)) => plan(&paths, &graph),
        Some(Err(error)) => {
            eprintln!("xtask: {error}; selecting everything");
            Plan::everything(&graph)
        }
        None => Plan::everything(&graph),
    };
    for (name, value) in [
        ("rust", plan.rust),
        ("desktop", plan.desktop),
        ("web", plan.web),
        ("js", plan.js),
        ("packages", plan.packages),
        ("website", plan.website),
        ("package", plan.package),
    ] {
        println!("{name}={value}");
    }
    println!("systems={}", json!(systems));
    println!("rust_matrix={}", rust_matrix(&plan, &systems));
    Ok(())
}

/// The backend's test jobs on a system: their name and the crates each tests.
fn backend_jobs(plan: &Plan, os: &str) -> Vec<(&'static str, String)> {
    let backend = plan
        .crates
        .iter()
        .map(String::as_str)
        .filter(|name| !CLIENT_PACKAGES.contains(name));
    let (server, rest): (Vec<_>, Vec<_>) =
        backend.partition(|name| os.starts_with("windows") && SERVER_CRATES.contains(name));
    [("backend", rest), ("backend server", server)]
        .into_iter()
        .filter(|(_, crates)| !crates.is_empty())
        .map(|(part, crates)| (part, crates.join(" ")))
        .collect()
}

/// The Rust jobs of a plan. Only selected ones: a job that starts to find out
/// that it has nothing to do still waits for a macOS runner.
fn rust_matrix(plan: &Plan, systems: &[&str]) -> Value {
    let mut jobs = Vec::new();
    for (part, selected) in [("backend", plan.rust), ("clients", plan.desktop)] {
        if selected {
            for os in systems {
                if part == "backend" {
                    for (part, crates) in backend_jobs(plan, os) {
                        jobs.push(json!({ "os": os, "part": part, "crates": crates }));
                    }
                } else {
                    jobs.push(json!({ "os": os, "part": part }));
                }
            }
            // Beside the tests, on a runner of its own: both compile everything.
            jobs.push(json!({ "os": "ubuntu-latest", "part": format!("{part} lint") }));
        }
    }
    if plan.web {
        jobs.push(json!({ "os": "ubuntu-latest", "part": "web" }));
    }
    json!({ "include": jobs })
}

#[cfg(test)]
#[path = "tests/plan.rs"]
mod tests;
