//! A model provider over HTTP that answers from a script and records every
//! request.

pub mod request;
pub mod script;
mod server;
pub mod wire;

use std::path::Path;
use std::process::ExitCode;

pub use server::{FakeProvider, Recorded};

/// The rules of a script; a scenario file works too: its `provider` rules are used.
pub fn rules(path: &Path) -> Result<Vec<script::Rule>, String> {
    let at = |error: String| format!("{}: {error}", path.display());
    let text = std::fs::read_to_string(path).map_err(|e| at(e.to_string()))?;
    let value: serde_json::Value = json5::from_str(&text).map_err(|e| at(e.to_string()))?;
    let rules = value.get("provider").unwrap_or(&value);
    serde_json::from_value(rules.clone()).map_err(|e| at(e.to_string()))
}

/// `xtask fake-provider --script FILE [--port N]`: the same server alone, for
/// manual and client QA.
pub fn run(args: Vec<String>) -> ExitCode {
    match serve(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xtask fake-provider: {error}");
            ExitCode::FAILURE
        }
    }
}

fn serve(args: Vec<String>) -> Result<(), String> {
    let mut script = None;
    let mut port = 0;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--script" => script = Some(value()?),
            "--port" => port = value()?.parse().map_err(|_| "--port is not a number")?,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let path = script.ok_or("--script FILE is required")?;
    let rules = rules(Path::new(&path))?;
    let runtime = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    runtime.block_on(async {
        let fake = FakeProvider::start(port).await.map_err(|e| e.to_string())?;
        fake.reset(rules);
        println!("fake provider at {}", fake.url());
        println!("Ctrl-C stops it. Gates open by themselves here.");
        fake.open_all_gates();
        tokio::signal::ctrl_c().await.map_err(|e| e.to_string())
    })
}
