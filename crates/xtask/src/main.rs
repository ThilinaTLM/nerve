//! Repository commands. See `docs/proposals/rust-migration/areas/12-repository-releases.md`.

use std::process::ExitCode;

mod check;
mod dev;
mod inventory;
mod run;
mod test;

const USAGE: &str = "usage: xtask <command>
  dev [--slot N] [app args]
  check [rust] [desktop] [web]
  test [--full | <package>...]
  inventory [--reference DIR] [--out DIR]";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("dev") => finish(dev::run_dev(&args.collect::<Vec<_>>())),
        Some("check") => finish(check::run_check(&args.collect::<Vec<_>>())),
        Some("test") => finish(test::run_tests(&args.collect::<Vec<_>>())),
        Some("inventory") => inventory::run(args),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
    }
}

fn finish(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("xtask: {message}");
            ExitCode::FAILURE
        }
    }
}
