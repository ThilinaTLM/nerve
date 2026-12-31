//! `xtask check policies`: repository rules that neither rustc nor Clippy
//! checks. One module per rule, each with a passing and a failing case.

mod crate_graph;
mod extension_naming;
mod json_writers;
mod lockstep_versions;
mod logging;
mod retired;
mod source_naming;
mod test_modules;

use std::fs;

use crate::plan::{git, graph};
use crate::run::repository_root;

pub fn run_policies() -> Result<(), String> {
    let root = repository_root();
    let files = git(&["ls-files", "--cached", "--others", "--exclude-standard"])?;
    let mut violations = crate_graph::violations(&graph()?);
    // `vendor/` holds other projects' code, which follows their rules.
    for file in files.lines().filter(|f| !f.starts_with("vendor/")) {
        // A file can be listed and already deleted.
        let Ok(text) = fs::read_to_string(root.join(file)) else {
            continue;
        };
        let found = test_modules::violations(file, &text)
            .into_iter()
            .chain(source_naming::violation(file))
            .chain(retired::violations(file, &text))
            .chain(extension_naming::violations(file, &text))
            .chain(lockstep_versions::violation(file, &text))
            .chain(logging::violations(file, &text))
            .chain(json_writers::violations(file, &text));
        violations.extend(found.map(|message| format!("{file}: {message}")));
    }
    if violations.is_empty() {
        println!("policies: ok");
        Ok(())
    } else {
        Err(format!("policies:\n{}", violations.join("\n")))
    }
}
