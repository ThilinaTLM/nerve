//! `xtask scenario`: plays the scenarios in `crates/xtask/scenarios` against a
//! running server, with a scripted model provider and no way to the outside.

mod client;
mod database;
mod file;
mod proxy;
mod run;
mod server;
mod steps;

use std::path::PathBuf;
use std::process::ExitCode;

use self::run::Options;
use self::server::Implementation;

pub fn run(args: Vec<String>) -> ExitCode {
    match command(args) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("xtask scenario: {error}");
            ExitCode::from(2)
        }
    }
}

fn existing(path: PathBuf) -> Result<PathBuf, String> {
    // The server runs in the scenario's folder.
    path.canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn command(args: Vec<String>) -> Result<ExitCode, String> {
    let checkout = existing(crate::run::repository_root())?;
    let scenarios = checkout.join("crates/xtask/scenarios");
    let mut paths = Vec::new();
    let (mut program, mut assets, mut keep) = (None, None, false);
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .map(PathBuf::from)
                .ok_or(format!("{arg} needs a value"))
        };
        match arg.as_str() {
            "--server" => program = Some(existing(value()?)?),
            "--assets" => assets = Some(existing(value()?)?),
            "--keep" => keep = true,
            other if other.starts_with('-') => return Err(format!("unknown argument {other}")),
            name => paths.push(scenarios.join(format!("{name}.json5"))),
        }
    }
    if paths.is_empty() {
        paths = file::all(&scenarios);
    }
    let options = Options {
        checkout,
        server: Implementation {
            program: program.ok_or("--server PATH is required")?,
            assets,
        },
        keep,
    };
    let runtime = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let mut failed = false;
    for path in &paths {
        let scenario = file::load(path, &scenarios)?;
        let started = std::time::Instant::now();
        match runtime.block_on(run::scenario(&options, &scenario)) {
            Ok(()) => println!("pass  {} ({:.1?})", scenario.name, started.elapsed()),
            Err(error) => {
                failed = true;
                println!("FAIL  {}: {error}", scenario.name);
            }
        }
    }
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}
