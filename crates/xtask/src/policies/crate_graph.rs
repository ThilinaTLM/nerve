//! The direct dependencies each crate may have on other crates of the
//! workspace (the migration's `README.md`, target layout). Backend crates reach
//! each other through traits wired in `nerve-server`, so that they can be built
//! and tested alone.

use crate::plan::Graph;

/// The native library, split.
const SYSTEM: [&str; 6] = [
    "nerve-files",
    "nerve-git",
    "nerve-media",
    "nerve-net",
    "nerve-process",
    "nerve-sandbox",
];
/// What every backend crate may use.
const SHARED: [&str; 4] = [
    "nerve-compat",
    "nerve-contracts",
    "nerve-protocol",
    "nerve-storage",
];

/// Edges the plan does not have, found when this rule was written. Each is a
/// question for the owner; remove the entry when the edge goes or the plan
/// takes it in.
const FOUND: [(&str, &str); 6] = [
    ("nerve-extensions", "nerve-config"),
    // The run engine calls its tools through the core's port.
    ("nerve-extensions", "nerve-core"),
    ("nerve-extensions", "nerve-pi"),
    ("nerve-tools", "nerve-core"),
    ("nerve-workspace", "nerve-pi"),
    // Launches implement the port `quick_script` calls them through.
    ("nerve-workspace", "nerve-extensions"),
];

/// The other edges, per crate; `None` for a crate without a rule.
fn extra(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "nerve-contracts" => &["nerve-contracts-derive"],
        "nerve-workspace" => &["nerve-config"],
        "nerve-extensions" => &["nerve-tools"],
        "nerve-server" => &[
            "nerve-config",
            "nerve-core",
            "nerve-extensions",
            "nerve-iroh",
            "nerve-log",
            "nerve-pi",
            "nerve-tools",
            "nerve-workspace",
        ],
        "nerve-client" => &["nerve-contracts", "nerve-iroh", "nerve-protocol"],
        "nerve-app" => &["nerve-client", "nerve-log", "nerve-ui"],
        "nerve-desktop" => &[
            "nerve-app",
            "nerve-client",
            "nerve-compat",
            "nerve-log",
            "nerve-ui",
        ],
        "nerve-lab" => &["nerve-app", "nerve-log", "nerve-ui"],
        "nerve-web" => &["nerve-app"],
        "nerve-android" => &["nerve-app", "nerve-client", "nerve-log"],
        "nerve-compat"
        | "nerve-contracts-derive"
        | "nerve-iroh"
        | "nerve-log"
        | "nerve-ui"
        | "nerve-web-serve"
        | "xtask"
        | "nerve-config"
        | "nerve-core"
        | "nerve-pi"
        | "nerve-protocol"
        | "nerve-storage"
        | "nerve-tools" => &[],
        name if SYSTEM.contains(&name) => &[],
        _ => return None,
    })
}

/// Whether `name` is a backend crate, which may use the shared and system ones.
fn backend(name: &str) -> bool {
    !matches!(
        name,
        "nerve-compat"
            | "nerve-contracts"
            | "nerve-contracts-derive"
            | "nerve-client"
            | "nerve-android"
            | "nerve-app"
            | "nerve-desktop"
            | "nerve-iroh"
            | "nerve-lab"
            | "nerve-log"
            | "nerve-ui"
            | "nerve-web"
            | "nerve-web-serve"
            | "xtask"
    )
}

pub fn violations(graph: &Graph) -> Vec<String> {
    let mut found = Vec::new();
    for (name, needs) in graph {
        let Some(extra) = extra(name) else {
            found.push(format!(
                "{name}: no dependency rule; add one in crates/xtask/src/policies/crate_graph.rs"
            ));
            continue;
        };
        for need in needs {
            let shared = backend(name)
                && (SHARED.contains(&need.as_str()) || SYSTEM.contains(&need.as_str()));
            // `nerve-protocol` and `nerve-compat` sit on the shared types.
            let base = name == "nerve-contracts" && need == "nerve-compat";
            let found_earlier = FOUND.contains(&(name.as_str(), need.as_str()));
            if !shared && !base && !found_earlier && !extra.contains(&need.as_str()) {
                found.push(format!("{name}: may not depend on {need}"));
            }
        }
    }
    found
}

#[cfg(test)]
#[path = "tests/crate_graph.rs"]
mod tests;
