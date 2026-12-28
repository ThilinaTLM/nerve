//! Every program logs with `tracing` through `nerve-log`, so that lines look the
//! same and `NERVE_LOG` filters all of them.

const MACROS: [&str; 5] = ["error", "warn", "info", "debug", "trace"];

pub fn violations(file: &str, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    if file.ends_with("Cargo.toml") && text.lines().any(|line| line.starts_with("env_logger")) {
        found.push("`env_logger` is not used; install a logger with `nerve-log`".to_owned());
    }
    // `nerve-log` tests the bridge from `log`.
    let checked = file.ends_with(".rs")
        && !file.starts_with("crates/nerve-log/")
        && !file.starts_with("crates/xtask/");
    if checked && text.lines().any(uses_log) {
        found.push("log with `tracing::warn!` and the like, not with the `log` crate".to_owned());
    }
    found
}

fn uses_log(line: &str) -> bool {
    line.match_indices("log::").any(|(at, path)| {
        let whole = !line[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
        let rest = &line[at + path.len()..];
        whole
            && MACROS.iter().any(|name| {
                rest.strip_prefix(name)
                    .is_some_and(|rest| rest.starts_with('!'))
            })
    })
}

#[cfg(test)]
#[path = "tests/logging.rs"]
mod tests;
