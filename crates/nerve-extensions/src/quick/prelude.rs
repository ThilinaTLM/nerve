//! The trusted code evaluated before a script: the SDK objects that forward to
//! `host.call`, the extensions' pure helpers and the libraries the script mentions.

use super::LibrarySources;
use super::libraries::libraries_prelude;
use super::limits::{
    PRINT_CELL_CHARS, PRINT_EDIT_FILES, PRINT_NESTED_COLUMNS, PRINT_ROWS, PRINT_STRING_CHARS,
    PRINT_VALUE_CHARS,
};
use super::registry::{Namespace, Registry};
use nerve_sandbox::Prelude;

const HEAD: &str = include_str!("../../js/sandbox/runtime-head.js");
const TAIL: &str = include_str!("../../js/sandbox/runtime-tail.js");
const HELPER_ERRORS: &str = include_str!("../../js/sandbox/helper-errors.js");

/// The head and tail were taken from the old server with today's limits written in.
const _: () = assert!(
    PRINT_STRING_CHARS == 2000
        && PRINT_ROWS == 100
        && PRINT_VALUE_CHARS == 8192
        && PRINT_CELL_CHARS == 300
        && PRINT_EDIT_FILES == 20
        && PRINT_NESTED_COLUMNS == 12
);

/// `jira.issues.get = (...args) => call("jira.issues.get", args)`, nested by group.
fn product(namespace: &Namespace) -> String {
    let mut groups: Vec<(&str, Vec<String>)> = Vec::new();
    for method in &namespace.methods {
        let (group, name) = method.path.rsplit_once('.').unwrap_or(("", &method.path));
        let entry = format!(
            "{name}: (...args) => call(\"{}\", args),",
            method.full_name()
        );
        match groups.iter_mut().find(|(known, _)| *known == group) {
            Some((_, entries)) => entries.push(entry),
            None => groups.push((group, vec![entry])),
        }
    }
    let body: Vec<String> = groups
        .iter()
        .map(|(group, entries)| {
            if group.is_empty() {
                format!("    {}", entries.join("\n    "))
            } else {
                format!(
                    "    {group}: {{\n      {}\n    }},",
                    entries.join("\n      ")
                )
            }
        })
        .collect();
    format!(
        "  globalThis.{} = {{\n{}\n  }};",
        namespace.id,
        body.join("\n")
    )
}

fn sdk_prelude(registry: &Registry) -> String {
    let with_methods: Vec<&Namespace> = registry
        .namespaces
        .iter()
        .filter(|n| !n.methods.is_empty())
        .collect();
    // `image` is a function and gets no guard; the head wraps it.
    let guarded: Vec<&str> = with_methods
        .iter()
        .filter(|n| n.callable.is_none())
        .map(|n| n.id.as_str())
        .collect();
    let guarded = serde_json::Value::from(guarded).to_string();
    let mut parts = vec![format!("(() => {{\n{HEAD}")];
    parts.extend(with_methods.iter().map(|n| product(n)));
    parts.push(format!("{}}})();", TAIL.replace("__GUARDED__", &guarded)));
    let mut helpers: Vec<&str> = Vec::new();
    for source in registry
        .namespaces
        .iter()
        .filter_map(|n| n.helpers.as_deref())
    {
        // One prelude per extension, which each of its namespaces may name.
        if !helpers.contains(&source) {
            helpers.push(source);
        }
    }
    parts.extend(
        helpers
            .iter()
            .map(|source| HELPER_ERRORS.replace("__PRELUDE__", source)),
    );
    parts.join("\n")
}

/// Everything evaluated before the module.
pub(super) fn preludes(
    code: &str,
    registry: &Registry,
    libraries: &dyn LibrarySources,
) -> Result<Vec<Prelude>, String> {
    let mut preludes = vec![Prelude {
        name: "nerve:sdk".into(),
        source: sdk_prelude(registry),
    }];
    let source = libraries_prelude(code, libraries)?;
    if !source.is_empty() {
        preludes.push(Prelude {
            name: "nerve:libraries".into(),
            source,
        });
    }
    Ok(preludes)
}

/// Wraps the script so a top-level `return value` works while top-level `await` keeps
/// working. The wrapper opens on the script's first line, so line numbers match.
pub(super) fn wrap(code: &str) -> String {
    format!("__nerveReturn(await (async () => {{{code}\n}})().catch(__nerveUncaught));")
}
