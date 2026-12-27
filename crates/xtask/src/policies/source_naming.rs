//! A source file's name says what is in it.

const RUST: [&str; 2] = ["helpers.rs", "utils.rs"];
const JAVASCRIPT: [&str; 6] = [
    "composition.ts",
    "helpers.ts",
    "operations.ts",
    "state.ts",
    "types.ts",
    "utils.ts",
];
/// The public type list of the extension API.
const ALLOWED: [&str; 1] = ["packages/extension-api/src/types.ts"];

pub fn violation(file: &str) -> Option<String> {
    let name = file.rsplit('/').next()?;
    let generic = if ["crates/", "packages/", "tools/"]
        .iter()
        .any(|folder| file.starts_with(folder))
    {
        RUST.contains(&name) || JAVASCRIPT.contains(&name)
    } else {
        false
    };
    (generic && !ALLOWED.contains(&file))
        .then(|| format!("`{name}` says nothing; name the file after what it holds"))
}

#[cfg(test)]
#[path = "tests/source_naming.rs"]
mod tests;
