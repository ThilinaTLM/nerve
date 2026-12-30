//! `xtask check [rust] [desktop] [web]`: format, Clippy and the browser build.

use std::process::Command;

use crate::files::{changed_files, format_files};
use crate::plan::{changed_paths, graph, plan};
use crate::run::{cargo, command, run};

/// The crates of the desktop and browser clients, left out of a bare `cargo`
/// command so that backend work never builds GPUI.
pub const CLIENT_PACKAGES: [&str; 8] = [
    "nerve-client",
    "nerve-ui",
    "nerve-app",
    "nerve-desktop",
    "nerve-web",
    "nerve-web-serve",
    "nerve-android",
    "nerve-lab",
];
const WASM_TARGET: &str = "wasm32-unknown-unknown";
/// What Clippy compiles for the browser.
const WEB_PACKAGES: [&str; 4] = ["nerve-client", "nerve-ui", "nerve-app", "nerve-web"];
/// The workspace crates the browser build may link. Any other one, and SQLite,
/// is backend code that leaked into it.
const WEB_ALLOWED: [&str; 9] = [
    "nerve-app",
    "nerve-client",
    "nerve-compat",
    "nerve-contracts",
    // A macro: it runs in the build and is not linked.
    "nerve-contracts-derive",
    "nerve-log",
    "nerve-protocol",
    "nerve-ui",
    "nerve-web",
];

const USAGE: &str = "usage: xtask check [rust|desktop|web|js|packages|website|policies|format]... [--base REV] [--dry-run]";

/// With parts named, checks those. Without, checks what changed since `--base`
/// (`origin/main` unless given).
pub fn run_check(args: &[String]) -> Result<(), String> {
    let mut parts: Vec<&str> = Vec::new();
    let (mut base, mut dry_run) = (None, false);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--base" => base = Some(args.next().ok_or(USAGE)?.as_str()),
            "--dry-run" => dry_run = true,
            "rust" | "desktop" | "web" | "js" | "packages" | "website" | "policies" | "format" => {
                parts.push(arg);
            }
            _ => return Err(USAGE.to_owned()),
        }
    }
    // Named, `format` covers the repository; selected, the changed files.
    let mut changed = None;
    if parts.is_empty() {
        changed = Some(changed_files(base.unwrap_or("origin/main"))?);
        let paths = changed_paths(base.unwrap_or("origin/main"))?;
        let plan = plan(&paths, &graph()?);
        // Policies are fast and cover files no other part reads.
        parts.extend(["policies", "format"]);
        parts.extend(
            [
                ("rust", plan.rust),
                ("desktop", plan.desktop),
                ("web", plan.web),
                ("js", plan.js),
                ("packages", plan.packages),
                ("website", plan.website),
            ]
            .into_iter()
            .filter_map(|(part, selected)| selected.then_some(part)),
        );
    }
    if dry_run {
        println!("{}", parts.join(" "));
        return Ok(());
    }
    for part in parts {
        match part {
            "rust" => rust()?,
            "desktop" => desktop()?,
            "web" => web()?,
            "js" => crate::js::run_js(&["check".to_owned()])?,
            "packages" => packages()?,
            "website" => website()?,
            "format" => match &changed {
                Some(files) => format_files(files, false)?,
                None => {
                    run(cargo(["fmt", "--all", "--check"]))?;
                    pnpm(&["exec", "oxfmt", "--check"])?;
                }
            },
            _ => crate::policies::run_policies()?,
        }
    }
    Ok(())
}

fn website() -> Result<(), String> {
    pnpm(&["--filter", "@nervekit/website^...", "run", "build"])?;
    pnpm(&["--filter", "@nervekit/website", "run", "check"])
}

fn pnpm(args: &[&str]) -> Result<(), String> {
    let mut pnpm = command("pnpm");
    pnpm.args(args);
    run(pnpm)
}

/// The published extension packages. Their builds type check; `check` scripts
/// are not run after them, because extension-sdk's removes what its build made.
fn packages() -> Result<(), String> {
    pnpm(&[
        "--filter",
        "@nervekit/extension-sdk...",
        "--filter",
        "@nervekit/extension-api",
        "run",
        "build",
    ])
}

/// Generated TypeScript types and Clippy of the default members.
fn rust() -> Result<(), String> {
    crate::gen_ts::run_gen_ts(&["--check".to_owned()])?;
    run(cargo(["clippy", "--all-targets", "--", "-D", "warnings"]))
}

fn desktop() -> Result<(), String> {
    let mut clippy = cargo(["clippy", "--all-targets"]);
    for package in CLIENT_PACKAGES {
        if package != "nerve-web" {
            clippy.args(["-p", package]);
        }
    }
    clippy.args(["--", "-D", "warnings"]);
    run(clippy)
}

fn web() -> Result<(), String> {
    let mut add_target = command("rustup");
    add_target.args(["target", "add", WASM_TARGET]);
    run(add_target)?;
    let mut clippy = cargo(["clippy", "--locked", "--target", WASM_TARGET]);
    for package in WEB_PACKAGES {
        clippy.args(["-p", package]);
    }
    clippy.args(["--", "-D", "warnings"]);
    let lints = crate::run::repository_root().join("crates/nerve-web/web-lints");
    clippy.env("CLIPPY_CONF_DIR", lints);
    run(clippy)?;
    web_tree(cargo([
        "tree",
        "--locked",
        "-p",
        "nerve-web",
        "--target",
        WASM_TARGET,
        "-e",
        "normal",
        "--prefix",
        "none",
        "--format",
        "{p}",
    ]))
}

fn web_tree(mut tree: Command) -> Result<(), String> {
    let output = tree
        .output()
        .map_err(|error| format!("cannot run `cargo tree`: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let tree = String::from_utf8_lossy(&output.stdout);
    let leaked = backend_crates(&tree);
    if leaked.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "the browser build links backend crates: {}",
            leaked.join(", ")
        ))
    }
}

/// The crates in `cargo tree --prefix none` output that a browser must not get.
fn backend_crates(tree: &str) -> Vec<&str> {
    let mut leaked: Vec<&str> = tree
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| {
            *name == "rusqlite" || name.starts_with("nerve-") && !WEB_ALLOWED.contains(name)
        })
        .collect();
    leaked.sort_unstable();
    leaked.dedup();
    leaked
}

#[cfg(test)]
#[path = "tests/check.rs"]
mod tests;
