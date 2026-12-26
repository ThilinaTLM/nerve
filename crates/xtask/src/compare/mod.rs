//! `xtask compare`: the same scenario against the TypeScript reference and a
//! candidate server, on the same slot, and a comparison of everything both left.
//! How to write scenarios: area 12's plan, "Writing comparison scenarios".

mod client;
mod diff;
mod normalize;
mod proxy;
mod report;
mod run;
mod scenario;
mod server;
mod snapshot;
mod steps;
mod surfaces;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use self::run::{Options, Outcome};
use self::server::Implementation;

pub fn run(args: Vec<String>) -> ExitCode {
    match command(args) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("xtask compare: {error}");
            ExitCode::from(2)
        }
    }
}

fn checkout() -> PathBuf {
    let root = crate::run::repository_root();
    root.canonicalize().unwrap_or(root)
}

/// The reference worktree lives below the main checkout, also for worktrees.
fn main_checkout(checkout: &Path) -> Result<PathBuf, String> {
    let output = std::process::Command::new("git")
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .current_dir(checkout)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    let common = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    common
        .parent()
        .map(Path::to_path_buf)
        .ok_or("cannot find the main checkout".to_owned())
}

/// A checkout with a built server, or a server's `main.js` or binary.
fn reference_server(path: &Path) -> Result<PathBuf, String> {
    let program = if path.is_dir() {
        path.join("packages/workbench-server/dist/main.js")
    } else {
        path.to_path_buf()
    };
    program.canonicalize().map_err(|_| {
        format!(
            "{} does not exist; the reference must be built (it is never built here)",
            program.display()
        )
    })
}

fn command(args: Vec<String>) -> Result<ExitCode, String> {
    let checkout = checkout();
    let scenarios = checkout.join("crates/xtask/scenarios");
    let mut names = Vec::new();
    let (mut all, mut list, mut coverage) = (false, false, false);
    let (mut same, mut candidate, mut assets, mut reference) = (false, None, None, None);
    let (mut candidate_only, mut keep) = (false, false);
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .map(PathBuf::from)
                .ok_or(format!("{arg} needs a value"))
        };
        match arg.as_str() {
            "--all" => all = true,
            "--list" => list = true,
            "--coverage" => coverage = true,
            "--self" => same = true,
            "--candidate" => candidate = Some(value()?),
            "--candidate-only" => candidate_only = true,
            "--assets" => assets = Some(value()?),
            "--reference" => reference = Some(value()?),
            "--keep" => keep = true,
            other if other.starts_with('-') => return Err(format!("unknown argument {other}")),
            name => names.push(name.to_owned()),
        }
    }

    let paths: Vec<PathBuf> = if all || list || coverage {
        scenario::all(&scenarios)
    } else {
        names
            .iter()
            .map(|name| {
                let direct = PathBuf::from(name);
                if direct.is_file() {
                    direct.canonicalize().unwrap_or(direct)
                } else {
                    scenarios.join(format!("{name}.json5"))
                }
            })
            .collect()
    };
    if paths.is_empty() {
        return Err("name a scenario, or --all, --list or --coverage".into());
    }
    let loaded: Vec<scenario::Scenario> = paths
        .iter()
        .map(|path| scenario::load(path, &scenarios))
        .collect::<Result<_, _>>()?;
    if list {
        for scenario in &loaded {
            println!("{}", scenario.name);
        }
        return Ok(ExitCode::SUCCESS);
    }
    if coverage {
        return run::coverage(&checkout, &loaded).map(|()| ExitCode::SUCCESS);
    }

    let reference = match reference {
        Some(path) => path,
        None => main_checkout(&checkout)?.join(".nerve/worktrees/reference"),
    };
    let candidate = match (same, candidate) {
        (true, None) if !candidate_only => Implementation {
            program: reference_server(&reference)?,
            assets: None,
        },
        (false, Some(program)) => Implementation {
            program: program
                .canonicalize()
                .map_err(|e| format!("{}: {e}", program.display()))?,
            // The server runs in the scenario's folder.
            assets: assets
                .map(|dir| {
                    dir.canonicalize()
                        .map_err(|e| format!("{}: {e}", dir.display()))
                })
                .transpose()?,
        },
        _ => return Err("give either --self or --candidate PATH".into()),
    };
    let reference = if candidate_only {
        candidate.clone()
    } else {
        Implementation {
            program: reference_server(&reference)?,
            assets: None,
        }
    };
    let options = Options {
        checkout,
        reference,
        candidate,
        candidate_only,
        keep,
    };

    let runtime = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let (mut passed, mut failed, mut errors, mut not_yet) = (0, 0, 0, 0);
    for scenario in &loaded {
        let started = std::time::Instant::now();
        match runtime.block_on(run::scenario(&options, scenario)) {
            Ok(Outcome::Passed) => {
                passed += 1;
                println!("pass     {} ({:.1?})", scenario.name, started.elapsed());
            }
            Ok(Outcome::NotYet(missing)) => {
                not_yet += 1;
                println!("not yet  {}: {}", scenario.name, missing.join(", "));
            }
            Ok(Outcome::Failed { summary, report }) => {
                failed += 1;
                println!("FAIL     {}\n{summary}", scenario.name);
                println!("report: {}", report.display());
            }
            Err(error) => {
                errors += 1;
                println!("ERROR    {}: {error}", scenario.name);
            }
        }
    }
    println!("{passed} passed, {failed} failed, {not_yet} not yet, {errors} errors");
    Ok(if errors > 0 {
        ExitCode::from(2)
    } else if failed > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}
