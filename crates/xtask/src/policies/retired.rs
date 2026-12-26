//! What the TypeScript application left behind stays gone.

const FOLDERS: [&str; 2] = ["packages/", "scripts/"];
/// The native addon the programs replaced.
const DEPENDENCIES: [&str; 2] = ["napi", "@nervekit/native"];

pub fn violations(file: &str, text: &str) -> Vec<String> {
    if let Some(folder) = FOLDERS.iter().find(|folder| file.starts_with(**folder)) {
        return vec![format!(
            "`{folder}` is retired; Rust goes in `crates/`, JavaScript in `js/`"
        )];
    }
    let cargo = file.ends_with("Cargo.toml");
    if !(cargo || file.ends_with("package.json")) {
        return Vec::new();
    }
    DEPENDENCIES
        .iter()
        .filter(|name| {
            text.lines().any(|line| {
                let line = line.trim_start().trim_start_matches('"');
                line.strip_prefix(**name)
                    .is_some_and(|rest| rest.starts_with(['"', ' ', '=', '.', '-']))
            })
        })
        .map(|name| format!("`{name}` is retired"))
        .collect()
}

#[cfg(test)]
#[path = "tests/retired.rs"]
mod tests;
