//! Outside its own folder an extension is named only by conversions of old
//! settings (see `docs/architecture/extension-platform.md`).

const NAMES: [&str; 7] = [
    "atlassian",
    "jira",
    "confluence",
    "tavily",
    "kroki",
    "imagegen",
    "image-explanation",
];
/// Each needs a reason; the list only shrinks.
const EXEMPT: [&str; 8] = [
    // `/jira/browse/KEY-1` is a URL shape of ticket trackers.
    "crates/nerve-core/src/conversations/title/references.rs",
    // The extensions themselves.
    "crates/nerve-extensions/",
    // Implement the image port, whose module is named after its extension.
    "crates/nerve-server/src/adapters/extensions/mod.rs",
    "crates/nerve-server/src/adapters/extensions/models.rs",
    // Converts old project files that name the retired tools.
    "crates/nerve-config/src/project/convert/",
    // Holds the notice of that conversion.
    "crates/nerve-config/src/project/types.rs",
    // Scripted example conversations of the mock lab.
    "crates/nerve-app/src/dev/",
    // These rules.
    "crates/xtask/src/policies/",
];

pub fn violations(file: &str, text: &str) -> Vec<String> {
    let scanned = ["crates/", "packages/", "tools/"]
        .iter()
        .any(|folder| file.starts_with(folder))
        && [".rs", ".ts", ".js", ".mjs", ".json"]
            .iter()
            .any(|end| file.ends_with(end));
    let test = file.contains("/tests/") || file.contains("/test/");
    // Generated and vendored files.
    let built = file.contains("/dist/") || file.contains("/assets/");
    if !scanned || test || built || EXEMPT.iter().any(|path| file.starts_with(path)) {
        return Vec::new();
    }
    text.lines()
        .enumerate()
        .filter_map(|(number, line)| {
            let line = line.trim();
            if line.starts_with("//") || line.starts_with('*') || line.starts_with("/*") {
                return None;
            }
            let lower = line.to_lowercase().replace("imagegenerat", "");
            let name = NAMES.iter().find(|name| lower.contains(*name))?;
            Some(format!(
                "line {}: names the extension `{name}`; use the registry",
                number + 1
            ))
        })
        .collect()
}

#[cfg(test)]
#[path = "tests/extension_naming.rs"]
mod tests;
