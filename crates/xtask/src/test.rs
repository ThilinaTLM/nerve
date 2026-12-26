//! `xtask test [--full | --base REV | <package>...]`: `cargo test` for the
//! backend's default members, for named packages, for what changed and what
//! depends on it, or for the clients too.

use std::process::Command;

use crate::check::CLIENT_PACKAGES;
use crate::plan::{changed_paths, graph, plan};
use crate::run::{cargo, run};

pub fn run_tests(args: &[String]) -> Result<(), String> {
    if args.iter().any(|arg| arg == "--full") {
        if args.len() > 1 {
            return Err("--full takes no other arguments".to_owned());
        }
        run(tests())?;
        // A second build: the clients' features must not reach the backend.
        let mut clients = tests();
        for package in CLIENT_PACKAGES {
            clients.args(["-p", package]);
        }
        return run(clients);
    }
    if let [flag, base] = args
        && flag == "--base"
    {
        return affected(base);
    }
    let mut test = tests();
    for package in args {
        if package.starts_with('-') {
            return Err(format!("unknown option `{package}`"));
        }
        test.args(["-p", package]);
    }
    run(test)
}

/// Goes on after a failure, so that one run reports every failing test.
fn tests() -> Command {
    cargo(["test", "--no-fail-fast"])
}

fn affected(base: &str) -> Result<(), String> {
    let crates = plan(&changed_paths(base)?, &graph()?).crates;
    if crates.is_empty() {
        println!("no crate changed");
        return Ok(());
    }
    // Two builds: the clients' features must not reach the backend.
    let (clients, backend): (Vec<_>, Vec<_>) = crates
        .iter()
        .partition(|name| CLIENT_PACKAGES.contains(&name.as_str()));
    for group in [backend, clients] {
        if !group.is_empty() {
            let mut test = tests();
            for name in group {
                test.args(["-p", name]);
            }
            run(test)?;
        }
    }
    Ok(())
}
