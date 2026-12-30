//! `xtask scenario`: plays the scenarios in `crates/xtask/scenarios` against a
//! running server, with a scripted model provider and no way to the outside.

pub(crate) mod client;
mod database;
mod file;
mod proxy;
mod run;
pub(crate) mod server;
mod steps;

use std::path::PathBuf;
use std::process::ExitCode;

use futures::StreamExt;

use self::run::Options;
use self::server::Implementation;
use crate::dev::{self, Profile};

/// How many scenarios run at once; each has a server, a slot and a provider of its own.
/// On four processors, as in CI, more than four only slow each other down.
/// `server::SLOTS` has room for two runs of ten.
fn parallel() -> usize {
    let processors = std::thread::available_parallelism().map_or(1, usize::from);
    (processors / 2).clamp(4, 10)
}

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
    // The server runs in the scenario's folder. Not `canonicalize`: its `\\?\`
    // paths on Windows take no `/`.
    if !path.exists() {
        return Err(format!("{} does not exist", path.display()));
    }
    std::path::absolute(&path).map_err(|e| format!("{}: {e}", path.display()))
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
    let (program, assets) = match program {
        Some(program) => (program, assets),
        None => {
            dev::build_server(Profile::Debug)?;
            let program = existing(dev::binary(Profile::Debug, "nerve-server"))?;
            (program, assets.or(Some(crate::js::assets_dir())))
        }
    };
    let options = Options {
        checkout,
        server: Implementation { program, assets },
        keep,
    };
    let runtime = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let mut loaded = Vec::new();
    for path in &paths {
        loaded.push(file::load(path, &scenarios)?);
    }
    let options = &options;
    let failed = runtime.block_on(async {
        let mut runs = futures::stream::iter(&loaded)
            .map(|scenario| async move {
                let started = std::time::Instant::now();
                (
                    scenario,
                    run::scenario(options, scenario).await,
                    started.elapsed(),
                )
            })
            .buffer_unordered(parallel());
        let mut failed = false;
        while let Some((scenario, result, took)) = runs.next().await {
            match result {
                Ok(()) => println!("pass  {} ({took:.1?})", scenario.name),
                Err(error) => {
                    failed = true;
                    println!("FAIL  {}: {error}", scenario.name);
                }
            }
        }
        failed
    });
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}
