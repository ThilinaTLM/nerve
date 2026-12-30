//! What a change selects. Used by `check` and `test` with `--base`, and by CI
//! through `ci-plan`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::check::CLIENT_PACKAGES;
use crate::run::{command, repository_root};

/// Files whose change can affect anything.
const EVERYTHING: [&str; 4] = [".cargo/", ".github/", "crates/xtask/", "rust-toolchain"];
const SYSTEMS: [&str; 3] = ["ubuntu-latest", "macos-latest", "windows-latest"];
/// Crates that are about the system they run on: any change to them is tested on
/// Windows and macOS too. Other crates only for a file with platform code in it,
/// see `platform_crates`.
const PLATFORM_CRATES: [&str; 5] = [
    "nerve-compat",
    "nerve-desktop",
    "nerve-files",
    "nerve-process",
    "nerve-storage",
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
const UNTESTED_CLIENTS: [&str; 4] = ["nerve-android", "nerve-lab", "nerve-web", "nerve-web-serve"];
const WEB_CRATES: [&str; 2] = ["nerve-web", "nerve-web-serve"];

#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// Clippy and tests of the backend.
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
            crates: graph.keys().cloned().collect(),
        }
    }
}

/// Crate name to the workspace crates it depends on directly.
pub type Graph = BTreeMap<String, BTreeSet<String>>;

pub fn plan(paths: &[String], graph: &Graph) -> Plan {
    let mut plan = Plan::default();
    let mut changed = BTreeSet::new();
    for path in paths {
        let path = path.as_str();
        if matches!(path, "Cargo.toml" | "Cargo.lock")
            || EVERYTHING.iter().any(|prefix| path.starts_with(prefix))
        {
            return Plan::everything(graph);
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

/// The crates to test on Windows and macOS for a change: `PLATFORM_CRATES` and
/// those where a changed file has code for one system. Their dependents are left
/// to Linux, and to the runs of everything before a release.
/// `read` returns the text of a changed file, or `None` when it is gone.
fn platform_crates(
    paths: &[String],
    graph: &Graph,
    read: impl Fn(&str) -> Option<String>,
) -> BTreeSet<String> {
    let mut crates = BTreeSet::new();
    for path in paths {
        if matches!(path.as_str(), "Cargo.toml" | "Cargo.lock")
            || EVERYTHING.iter().any(|prefix| path.starts_with(prefix))
        {
            crates.extend(PLATFORM_CRATES.map(str::to_owned));
        } else if let Some(name) = path
            .strip_prefix("crates/")
            .and_then(|rest| rest.split('/').next())
            && (PLATFORM_CRATES.contains(&name)
                || read(path).is_some_and(|text| has_platform_code(&text)))
        {
            crates.insert(name.to_owned());
        }
    }
    crates.retain(|name| graph.contains_key(name));
    crates
}

/// Whether a source file or manifest has a `cfg` for an operating system.
fn has_platform_code(text: &str) -> bool {
    text.lines().any(|line| {
        line.contains("cfg")
            && ["windows", "macos", "unix", "target_os"]
                .iter()
                .any(|system| line.contains(system))
    })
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

/// `xtask ci-plan [--base REV [--no-macos]]`: `name=value` lines for `$GITHUB_OUTPUT`.
///
/// With a base (pull requests, pushes), Linux tests what the change affects, and
/// Windows and macOS only its platform code: those runners are slow and scarce.
/// Without one (Release: Cut, nightly, by hand), or when the base is unknown,
/// everything runs on every system.
///
/// `--no-macos` is for pull requests: GitHub is often out of those runners, and a
/// job that never gets one fails the pull request.
pub fn run_ci_plan(args: &[String]) -> Result<(), String> {
    let (base, macos) = match args {
        [] => (None, true),
        [flag, rev] if flag == "--base" => (Some(rev), true),
        [flag, rev, no] if flag == "--base" && no == "--no-macos" => (Some(rev), false),
        _ => return Err("usage: xtask ci-plan [--base REV [--no-macos]]".to_owned()),
    };
    let systems: Vec<&str> = SYSTEMS
        .into_iter()
        .filter(|os| macos || !os.starts_with("macos"))
        .collect();
    let graph = graph()?;
    let changed = base.and_then(|base| {
        changed_paths(base)
            .inspect_err(|error| eprintln!("xtask: {error}; selecting everything"))
            .ok()
    });
    let (plan, platform) = match &changed {
        Some(paths) => {
            let root = repository_root();
            let read = |path: &str| std::fs::read_to_string(root.join(path)).ok();
            let platform = platform_crates(paths, &graph, read);
            (plan(paths, &graph), Some(platform))
        }
        None => (Plan::everything(&graph), None),
    };
    for (name, value) in [
        ("rust", plan.rust),
        ("desktop", plan.desktop),
        ("web", plan.web),
        ("js", plan.js),
        ("packages", plan.packages),
        ("website", plan.website),
    ] {
        println!("{name}={value}");
    }
    println!(
        "js_systems={}",
        json!(js_systems(changed.as_deref(), &systems))
    );
    println!(
        "rust_matrix={}",
        rust_matrix(&plan, platform.as_ref(), &systems)
    );
    Ok(())
}

/// The launcher finds and starts each system's programs; the other JavaScript is
/// the same everywhere.
fn js_systems<'a>(changed: Option<&[String]>, systems: &'a [&'a str]) -> &'a [&'a str] {
    let everywhere = changed.is_none_or(|paths| {
        paths.iter().any(|path| {
            path.starts_with("packages/launcher/")
                || EVERYTHING.iter().any(|prefix| path.starts_with(prefix))
        })
    });
    if everywhere { systems } else { &systems[..1] }
}

/// The Rust jobs of a plan: `crates` to test, whether they are a `partial` set,
/// and whether to run the `scenarios`. Only selected jobs: one that starts to find out that it has
/// nothing to do still waits for a runner.
///
/// `platform` names the crates to test on Windows and macOS; `None` is
/// everything. The part keys the cache, which these runs share because GitHub
/// keeps only 10 GB. Fewer crates build their dependencies with other features,
/// so the clients are always tested together, which takes no longer, and a
/// `partial` backend run must not save the cache. It also builds the server,
/// which its tests do not cover.
fn rust_matrix(plan: &Plan, platform: Option<&BTreeSet<String>>, systems: &[&str]) -> Value {
    let mut jobs = Vec::new();
    for (part, selected) in [("backend", plan.rust), ("clients", plan.desktop)] {
        if !selected {
            continue;
        }
        let of_part = |crates: &BTreeSet<String>| {
            crates
                .iter()
                .map(String::as_str)
                .filter(|name| CLIENT_PACKAGES.contains(name) == (part == "clients"))
                // Browser and Android programs, and a tool: Clippy covers them.
                .filter(|name| !UNTESTED_CLIENTS.contains(name))
                .collect::<Vec<_>>()
                .join(" ")
        };
        for &os in systems {
            let platform = platform.filter(|_| os != SYSTEMS[0]);
            let mut crates = of_part(platform.unwrap_or(&plan.crates));
            if platform.is_some() && crates.is_empty() {
                continue;
            }
            let partial = platform.is_some() && part == "backend";
            if platform.is_some() && part == "clients" {
                crates = of_part(&CLIENT_PACKAGES.map(str::to_owned).into());
            }
            jobs.push(json!({
                "os": os,
                "part": part,
                "crates": crates,
                "partial": partial,
                "scenarios": part == "backend" && platform.is_none() && os != SYSTEMS[0],
            }));
        }
        // Beside the tests, on a runner of its own: both compile everything.
        jobs.push(json!({ "os": SYSTEMS[0], "part": format!("{part} lint") }));
    }
    if plan.web {
        jobs.push(json!({ "os": SYSTEMS[0], "part": "web" }));
    }
    json!({ "include": jobs })
}

#[cfg(test)]
#[path = "tests/plan.rs"]
mod tests;
