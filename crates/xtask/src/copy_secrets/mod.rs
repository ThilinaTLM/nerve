//! `xtask storage copy-secrets --slot N [--source HOME] [--access-tokens]`:
//! gives a stopped slot the source's (`~/.nerve`) API keys and accounts, never a
//! refresh token. The work is the hidden `nerve-server storage copy-secrets`.

use crate::run::{cargo, repository_root, run};
use crate::slot::Slot;

pub fn run_copy_secrets(args: &[String]) -> Result<(), String> {
    let passed = arguments(args)?;
    let mut server = cargo([
        "run",
        "--quiet",
        "--package",
        "nerve-server",
        "--",
        "storage",
        "copy-secrets",
    ]);
    server.args(passed);
    run(server)
}

/// The server's arguments: a slot number becomes its home.
fn arguments(args: &[String]) -> Result<Vec<String>, String> {
    let mut args = args.to_vec();
    if !args.iter().any(|arg| arg == "--slot") {
        return Err("copy-secrets needs --slot N".to_owned());
    }
    let slot = Slot::from_args(&repository_root(), &mut args)?;
    // Slot 1 holds the data of the daemon the developers work in.
    if slot.number == 1 {
        return Err("copy-secrets never writes into slot 1".to_owned());
    }
    slot.check_paths()?;
    let mut from = None;
    if let Some(at) = args.iter().position(|arg| arg == "--source") {
        from = Some(args.get(at + 1).cloned().ok_or("--source takes a home")?);
        args.drain(at..=at + 1);
    }
    let from = match from {
        Some(from) => from,
        None => std::env::home_dir()
            .ok_or("no home folder; name the source")?
            .join(".nerve")
            .display()
            .to_string(),
    };
    let mut passed = vec![
        "--from".to_owned(),
        from,
        "--to".to_owned(),
        slot.home.display().to_string(),
    ];
    passed.append(&mut args);
    Ok(passed)
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
