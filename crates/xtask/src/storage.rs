//! `xtask storage copy|rehearse|validate-history|migrator-check`. The first three build
//! `nerve-server` and run its hidden `storage` subcommand: `xtask` links no server crate.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde_json::Value;

use crate::run::{cargo, command, repository_root, run};
use crate::slot::{Slot, slots};

const USAGE: &str =
    "usage: xtask storage copy [--from <home>] [--slot N | --to <home>] [--keep-oauth-sign-ins]
       xtask storage rehearse --from <home> --slot N [--corrupt PRESET] [--keep] [--force-reset]
       xtask storage validate-history --home <stopped home>
       xtask storage migrator-check";

pub fn run_storage(args: &[String]) -> Result<(), String> {
    let args: Vec<&String> = args.iter().filter(|arg| *arg != "--").collect();
    match args.first().map(|arg| arg.as_str()) {
        Some("copy") => copy(&args[1..]),
        Some("validate-history") => server(&args, None),
        Some("rehearse") => server(&args, Some(&slots(&repository_root()))),
        Some("migrator-check") => {
            check_migrator(&repository_root().join("crates/nerve-storage/migrator"))
        }
        _ => Err(USAGE.to_owned()),
    }
}

#[derive(Debug, PartialEq)]
struct Copy {
    from: PathBuf,
    /// Set when the copy goes to a development slot.
    slot: Option<Slot>,
    to: PathBuf,
    keep_sign_ins: bool,
}

/// From `~/.nerve` into slot 1 unless told otherwise, as `pnpm storage:copy` did; `--to`
/// names any other destination, as `storage:clone` did.
fn copy_options(args: &[&String], repository: &Path, user_home: &Path) -> Result<Copy, String> {
    let mut from = None;
    let mut to = None;
    let mut number = None;
    let mut keep_sign_ins = false;
    let mut args = args.iter().map(|arg| arg.as_str());
    while let Some(key) = args.next() {
        if key == "--keep-oauth-sign-ins" {
            keep_sign_ins = true;
            continue;
        }
        let option = match key {
            "--from" => &mut from,
            "--to" => &mut to,
            "--slot" => &mut number,
            _ => return Err(format!("Unknown option {key}")),
        };
        let value = args
            .next()
            .filter(|value| !value.is_empty() && !value.starts_with("--"))
            .ok_or_else(|| format!("Expected --option value, got {key}"))?;
        if option.replace(value).is_some() {
            return Err(format!("Duplicate option {key}"));
        }
    }
    if to.is_some() && number.is_some() {
        return Err("Give --slot or --to, not both".to_owned());
    }
    let absolute = |path: &str| std::path::absolute(path).map_err(|error| error.to_string());
    let from = match from {
        Some(from) => absolute(from)?,
        None => user_home.join(".nerve"),
    };
    let slot = match to {
        Some(_) => None,
        None => {
            let text = number.unwrap_or("1");
            let invalid = || "--slot takes a number from 1 to 100".to_owned();
            if text.starts_with('0') || !text.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(invalid());
            }
            Some(Slot::new(repository, text.parse().map_err(|_| invalid())?)?)
        }
    };
    let to = match (to, &slot) {
        (Some(to), _) => absolute(to)?,
        (None, Some(slot)) => slot.home.clone(),
        (None, None) => return Err(USAGE.to_owned()),
    };
    Ok(Copy {
        from,
        slot,
        to,
        keep_sign_ins,
    })
}

fn copy(args: &[&String]) -> Result<(), String> {
    let user_home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .ok_or("the home directory is unknown")?;
    let options = copy_options(args, &repository_root(), Path::new(&user_home))?;
    if let Some(slot) = &options.slot {
        slot.check_paths()?;
    }
    let mut server = cargo(["run", "--quiet", "--package", "nerve-server", "--"]);
    server
        .args(["storage", "copy", "--from"])
        .arg(&options.from);
    server.arg("--to").arg(&options.to);
    if options.keep_sign_ins {
        server.arg("--keep-oauth-sign-ins");
    }
    println!(
        "Copying stopped Nerve home {} to {}",
        options.from.display(),
        options.to.display()
    );
    run(server)
}

fn server(args: &[&String], slots: Option<&Path>) -> Result<(), String> {
    let mut server = cargo([
        "run",
        "--quiet",
        "--package",
        "nerve-server",
        "--",
        "storage",
    ]);
    server.args(args);
    if let Some(slots) = slots {
        server.arg("--slots").arg(slots);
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
        return Err(
            "crates/nerve-storage/migrator/dist/main.js does not match main.js.sha256".to_owned(),
        );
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

#[cfg(test)]
#[path = "tests/storage.rs"]
mod tests;
