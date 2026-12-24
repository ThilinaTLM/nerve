//! Repository commands. See `docs/proposals/rust-migration/areas/12-repository-releases.md`.

use std::process::ExitCode;

mod inventory;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("inventory") => inventory::run(args),
        _ => {
            eprintln!("usage: xtask inventory [--reference DIR] [--out DIR]");
            ExitCode::FAILURE
        }
    }
}
