//! `xtask fix [--base REV]`: the formatters and the safe lint fixes, on the
//! files changed since `--base` (`HEAD` unless given). Clippy's are not applied
//! automatically.

use crate::files::{changed_files, format_files};
use crate::run::{command, run};

pub fn run_fix(args: &[String]) -> Result<(), String> {
    let base = match args {
        [] => "HEAD",
        [flag, base] if flag == "--base" => base,
        _ => return Err("usage: xtask fix [--base REV]".to_owned()),
    };
    let files = changed_files(base)?;
    let rust: Vec<&String> = files.iter().filter(|f| f.ends_with(".rs")).collect();
    if !rust.is_empty() {
        // One file at a time would also format the modules it declares.
        let mut rustfmt = command("rustfmt");
        rustfmt.args(["--edition", "2024"]).args(rust);
        run(rustfmt)?;
    }
    format_files(&files, true)
}
