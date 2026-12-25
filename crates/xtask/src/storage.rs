//! `xtask storage copy|rehearse|validate-history|migrator-check`. The first three build
//! `nerve-server` and run its hidden `storage` subcommand: `xtask` links no server crate.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::Stdio;

use serde_json::Value;

use crate::run::{cargo, command, repository_root, run};

const USAGE: &str = "usage: xtask storage copy --from <home> --to <home> [--keep-oauth-sign-ins]
       xtask storage rehearse --from <home> --slot N [--corrupt PRESET] [--keep] [--force-reset]
       xtask storage validate-history --home <stopped home>
       xtask storage migrator-check";

pub fn run_storage(args: &[String]) -> Result<(), String> {
    let args: Vec<&String> = args.iter().filter(|arg| *arg != "--").collect();
    match args.first().map(|arg| arg.as_str()) {
        Some("copy" | "validate-history") => server(&args, None),
        Some("rehearse") => server(&args, Some(&repository_root().join("data"))),
        Some("migrator-check") => check_migrator(&repository_root().join("js/migrator")),
        _ => Err(USAGE.to_owned()),
    }
}

fn server(args: &[&String], data: Option<&Path>) -> Result<(), String> {
    let mut server = cargo([
        "run",
        "--quiet",
        "--package",
        "nerve-server",
        "--",
        "storage",
    ]);
    server.args(args);
    if let Some(data) = data {
        server.arg("--data").arg(data);
    }
    run(server)
}

/// The committed bundle is what was built: its hash, and the steps it says it holds.
fn check_migrator(migrator: &Path) -> Result<(), String> {
    let dist = migrator.join("dist");
    let read = |path: &Path| {
        std::fs::read_to_string(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))
    };
    let recorded = read(&dist.join("main.js.sha256"))?;
    let script = "process.stdout.write(require('node:crypto').createHash('sha256')\
                  .update(require('node:fs').readFileSync('main.js')).digest('hex'))";
    let hashed = command("node")
        .current_dir(&dist)
        .args(["-e", script])
        .output()
        .map_err(|error| format!("cannot run node: {error}"))?;
    if recorded.split_whitespace().next() != std::str::from_utf8(&hashed.stdout).ok() {
        return Err("js/migrator/dist/main.js does not match main.js.sha256".to_owned());
    }
    let lock: Value = serde_json::from_str(&read(&migrator.join("migrations.lock.json"))?)
        .map_err(|error| format!("migrations.lock.json is invalid: {error}"))?;
    if metadata(&dist)? != lock {
        return Err("the bundle's steps differ from migrations.lock.json".to_owned());
    }
    println!("The migrator bundle matches its hash and its lock.");
    Ok(())
}

fn metadata(dist: &Path) -> Result<Value, String> {
    let failed = |error: std::io::Error| format!("cannot run the migrator: {error}");
    let mut child = command("node")
        .current_dir(dist)
        .arg("main.js")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        return Err("cannot talk to the migrator".to_owned());
    };
    // Stdin stays open until the answer: its end kills the migrator.
    writeln!(stdin, r#"{{"op":"metadata","home":""}}"#).map_err(failed)?;
    let mut line = String::new();
    BufReader::new(stdout)
        .read_line(&mut line)
        .map_err(failed)?;
    child.wait().map_err(failed)?;
    drop(stdin);
    let message: Value = serde_json::from_str(&line)
        .map_err(|error| format!("unexpected migrator answer: {error}"))?;
    match message["type"].as_str() {
        Some("done") => Ok(message["result"].clone()),
        _ => Err(format!("the migrator failed: {}", message["message"])),
    }
}
