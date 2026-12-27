//! `xtask qa`: a throwaway Nerve to check a change by running it. `serve` starts
//! one with a model that costs nothing (scripted) or little (`--live`); `ask` and
//! `rpc` talk to it, or to any other development slot that runs.

mod ask;
mod serve;
mod transcript;

use std::process::ExitCode;

use serde_json::Value;

use crate::run::repository_root;
use crate::scenario::client::{Connection, Inbox};
use crate::scenario::server::token;
use crate::slot::Slot;

const USAGE: &str = "usage: xtask qa <command>
  serve [--slot N] [--live [--model ID]] [--script FILE] [--resume] [--release]
      starts a Nerve on a fresh home and runs until it is stopped
  ask TEXT [--slot N] [--conversation ID] [--rules ID] [--timeout SECONDS] [--full]
      sends a prompt and prints what the agent did
  rpc METHOD [PARAMS_JSON] [--slot N]
      one protocol request; prints the result as JSON";

/// `serve` deletes the homes of these slots, so nothing else may use them.
const SLOTS: std::ops::RangeInclusive<u16> = 60..=69;

pub fn run(args: Vec<String>) -> ExitCode {
    if args.iter().any(|arg| arg == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let mut args = args.into_iter();
    let command = args.next();
    let rest = args.collect();
    let result = match command.as_deref() {
        Some("serve") => serve::run(rest).map(|()| ExitCode::SUCCESS),
        Some("ask") => ask::run(rest),
        Some("rpc") => rpc(rest).map(|()| ExitCode::SUCCESS),
        _ => Err(USAGE.to_owned()),
    };
    result.unwrap_or_else(|error| {
        eprintln!("xtask qa: {error}");
        ExitCode::from(2)
    })
}

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Runtime::new().map_err(|e| e.to_string())
}

/// Takes `name VALUE` out of `args`.
fn option(args: &mut Vec<String>, name: &str) -> Result<Option<String>, String> {
    let Some(at) = args.iter().position(|arg| arg == name) else {
        return Ok(None);
    };
    if at + 1 >= args.len() {
        return Err(format!("{name} needs a value"));
    }
    args.remove(at);
    Ok(Some(args.remove(at)))
}

fn flag(args: &mut Vec<String>, name: &str) -> bool {
    let before = args.len();
    args.retain(|arg| arg != name);
    args.len() != before
}

/// The running slot to talk to: `--slot N`, else the only `qa serve` that runs.
fn running(args: &mut Vec<String>) -> Result<Slot, String> {
    let root = repository_root();
    if args.iter().any(|arg| arg == "--slot") {
        let slot = Slot::from_args(&root, args)?;
        refuse_developers_slot(&slot)?;
        return if slot.healthy() {
            Ok(slot)
        } else {
            Err(format!("no Nerve runs on slot {}", slot.number))
        };
    }
    let mut found: Vec<Slot> = SLOTS
        .filter_map(|number| Slot::new(&root, number).ok())
        .filter(Slot::healthy)
        .collect();
    match (found.pop(), found.len()) {
        (Some(slot), 0) => Ok(slot),
        (None, _) => Err("no QA Nerve runs; start one with `cargo xtask qa serve`".to_owned()),
        (Some(last), _) => {
            let numbers: Vec<String> = found
                .iter()
                .chain([&last])
                .map(|slot| slot.number.to_string())
                .collect();
            Err(format!(
                "several QA slots run; pass --slot with one of {}",
                numbers.join(", ")
            ))
        }
    }
}

/// Slot 1 is where the developers work, and the hosting slot runs the caller.
fn refuse_developers_slot(slot: &Slot) -> Result<(), String> {
    let hosting = std::env::var_os("NERVE_HOME").is_some_and(|home| slot.home == *home);
    if slot.number == 1 || hosting {
        return Err(format!(
            "slot {} holds real work; QA uses another slot",
            slot.number
        ));
    }
    Ok(())
}

/// A connection to `channel` that offers `operations`.
async fn connect(
    slot: &Slot,
    channel: &str,
    operations: &[&str],
    inbox: &Inbox,
) -> Result<Connection, String> {
    let operations: Vec<String> = operations.iter().map(|&name| name.to_owned()).collect();
    let token = token(&slot.home)?;
    Connection::open(slot.http, channel, &token, &operations, inbox.clone()).await
}

/// One request, on whichever channel offers the method.
async fn call(slot: &Slot, method: &str, params: Value) -> Result<Value, String> {
    let wanted = format!("operation.{method}");
    for channel in ["conversations", "workbench"] {
        let connection = connect(slot, channel, &[method], &Inbox::default()).await?;
        if connection.capabilities.contains(&wanted) {
            let answer = request(&connection, method, params).await;
            connection.close(false).await;
            return answer;
        }
        connection.close(false).await;
    }
    Err(format!(
        "the server offers no operation {method}; they are listed in \
         crates/nerve-contracts/src/domains"
    ))
}

async fn request(connection: &Connection, method: &str, params: Value) -> Result<Value, String> {
    let timeout = std::time::Duration::from_secs(60);
    connection
        .request(method, params, timeout)
        .await?
        .map_err(|error| format!("{method} was refused: {error}"))
}

fn rpc(mut args: Vec<String>) -> Result<(), String> {
    let slot = running(&mut args)?;
    let (method, params) = match args.as_slice() {
        [method] => (method, serde_json::json!({})),
        [method, params] => (
            method,
            json5::from_str(params).map_err(|e| format!("the parameters are not JSON: {e}"))?,
        ),
        _ => return Err(USAGE.to_owned()),
    };
    let result = runtime()?.block_on(call(&slot, method, params))?;
    println!(
        "{}",
        serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
    );
    Ok(())
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
