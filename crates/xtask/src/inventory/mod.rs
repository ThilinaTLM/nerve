//! `xtask inventory`: lists what the TypeScript reference has
//! (`docs/proposals/rust-migration/verification.md`, "Inventory").
//!
//! The lists are written by `js/tools/reference-texts`, which reads TypeScript
//! with the reference's own compiler. Comparing them with the Rust side comes
//! when there is a Rust side to compare.

use std::path::Path;
use std::process::{Command, ExitCode};

/// Runs the extractor with `args` (`--reference DIR`, `--out DIR`).
pub fn run(args: impl Iterator<Item = String>) -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let status = Command::new("node")
        .arg(root.join("js/tools/reference-texts/inventory.ts"))
        .args(args)
        .status();
    match status {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("xtask inventory: cannot run node: {error}");
            ExitCode::FAILURE
        }
    }
}
