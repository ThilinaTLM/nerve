//! `xtask fix [--base REV]`: the formatters and the safe lint fixes, on the
//! files changed since `--base` (`HEAD` unless given). Clippy's are not applied
//! automatically.

use crate::files::{changed_files, format_files};

pub fn run_fix(args: &[String]) -> Result<(), String> {
    let base = match args {
        [] => "HEAD",
        [flag, base] if flag == "--base" => base,
        _ => return Err("usage: xtask fix [--base REV]".to_owned()),
    };
    format_files(&changed_files(base)?, true)
}
