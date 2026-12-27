//! Running the tools `xtask` commands are made of, at the repository root.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn repository_root() -> PathBuf {
    // A copied binary works on the checkout it is started in.
    if let Ok(current) = std::env::current_dir()
        && let Some(root) = current
            .ancestors()
            .find(|folder| folder.join("crates/xtask/Cargo.toml").is_file())
    {
        return root.to_owned();
    }
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest.ancestors().nth(2).unwrap_or(manifest).to_owned()
}

/// A command at the repository root. `pnpm` is a `.cmd` file on Windows,
/// which `Command` only finds by its full name.
pub fn command(program: &str) -> Command {
    let program = if cfg!(windows) && program == "pnpm" {
        "pnpm.cmd"
    } else {
        program
    };
    let mut command = Command::new(program);
    command.current_dir(repository_root());
    command
}

pub fn cargo<I: IntoIterator<Item = S>, S: AsRef<OsStr>>(args: I) -> Command {
    let mut command = command(env!("CARGO"));
    command.args(args);
    command
}

/// Prints the command, runs it and reports a failure as a message.
pub fn run(mut command: Command) -> Result<(), String> {
    let line = std::iter::once(command.get_program())
        .chain(command.get_args())
        .map(|part| part.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ");
    eprintln!("$ {line}");
    let status = command
        .status()
        .map_err(|error| format!("cannot run `{line}`: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`{line}` failed ({status})"))
    }
}
