//! `xtask check [rust] [desktop] [web]`: format, Clippy and the browser build.

use std::process::Command;

use crate::run::{cargo, command, run};

/// The crates of the desktop and browser clients, left out of a bare `cargo`
/// command so that backend work never builds GPUI.
pub const CLIENT_PACKAGES: [&str; 7] = [
    "nerve-client",
    "nerve-ui",
    "nerve-app",
    "nerve-desktop",
    "nerve-web",
    "nerve-web-serve",
    "nerve-lab",
];
const WASM_TARGET: &str = "wasm32-unknown-unknown";
/// What Clippy compiles for the browser.
const WEB_PACKAGES: [&str; 4] = ["nerve-client", "nerve-ui", "nerve-app", "nerve-web"];
/// The workspace crates the browser build may link. Any other one, and SQLite,
/// is backend code that leaked into it.
const WEB_ALLOWED: [&str; 7] = [
    "nerve-app",
    "nerve-client",
    "nerve-compat",
    "nerve-contracts",
    "nerve-protocol",
    "nerve-ui",
    "nerve-web",
];

pub fn run_check(args: &[String]) -> Result<(), String> {
    let parts: Vec<&str> = if args.is_empty() {
        vec!["rust", "desktop", "web"]
    } else {
        args.iter().map(String::as_str).collect()
    };
    for part in parts {
        match part {
            "rust" => rust()?,
            "desktop" => desktop()?,
            "web" => web()?,
            other => return Err(format!("unknown check `{other}`: rust, desktop or web")),
        }
    }
    Ok(())
}

/// Format of every crate and Clippy of the default members.
fn rust() -> Result<(), String> {
    run(cargo(["fmt", "--all", "--check"]))?;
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
