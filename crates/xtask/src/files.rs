//! Formatting the changed files, and linting the JavaScript among them.

use crate::plan::changed_paths;
use crate::run::{command, repository_root, run};

const FORMATTED: [&str; 12] = [
    "css", "html", "js", "json", "json5", "jsonc", "md", "mjs", "toml", "ts", "yaml", "yml",
];
/// Changed since the merge base with `base`, without the deleted ones.
pub fn changed_files(base: &str) -> Result<Vec<String>, String> {
    let root = repository_root();
    let mut files = changed_paths(base)?;
    files.retain(|file| root.join(file).is_file());
    Ok(files)
}

fn extension(file: &str) -> &str {
    file.rsplit_once('.').map_or("", |(_, extension)| extension)
}

pub fn format_files(files: &[String], write: bool) -> Result<(), String> {
    let rust: Vec<&String> = files
        .iter()
        .filter(|file| extension(file) == "rs")
        .collect();
    if !rust.is_empty() {
        // One file at a time would also format the modules it declares.
        let mut rustfmt = command("rustfmt");
        rustfmt.args(["--edition", "2024"]);
        if !write {
            rustfmt.arg("--check");
        }
        rustfmt.args(rust);
        run(rustfmt)?;
    }
    let lint: Vec<&String> = files
        .iter()
        .filter(|file| matches!(extension(file), "js" | "mjs" | "ts"))
        .collect();
    if !lint.is_empty() {
        let mut oxlint = command("pnpm");
        oxlint.args([
            "exec",
            "oxlint",
            "--deny-warnings",
            "--no-error-on-unmatched-pattern",
        ]);
        if write {
            oxlint.arg("--fix");
        }
        oxlint.args(lint);
        run(oxlint)?;
    }
    let format: Vec<&String> = files
        .iter()
        .filter(|file| FORMATTED.contains(&extension(file)))
        .collect();
    if !format.is_empty() {
        let mut oxfmt = command("pnpm");
        oxfmt.args(["exec", "oxfmt", "--no-error-on-unmatched-pattern"]);
        if !write {
            oxfmt.arg("--check");
        }
        oxfmt.args(format);
        run(oxfmt)?;
    }
    Ok(())
}
