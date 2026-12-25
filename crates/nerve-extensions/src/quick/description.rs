//! The `quick_script` tool description. It is a cache-stable index: it changes only when
//! the set of configured namespaces changes.

use super::error::HostErrorCode;
use super::limits::{PRINT_ROWS, PRINT_STRING_CHARS, SCRIPT_MAX_SDK_CALLS, render_limits};
use super::registry::{Namespace, Registry};

const INTRO: &str = "Run a sandboxed JavaScript script that calls the SDK namespaces below; only its output returns: console.log and the value of the last expression. Use it to loop over, filter and join several calls in one step; python_exec for general Python, bash for the local machine.\nSandbox: ES module with top-level await; type annotations are ignored; no imports, Node APIs, JSX or direct network and filesystem (use web.*, files.*). Globals: console, sleep(ms), setTimeout/setInterval, URL, URLSearchParams, TextEncoder/TextDecoder, atob/btoa; no fetch, crypto or Intl (toLocale* ignores the locale).";

const CONVENTIONS: &str = "Conventions: methods are `namespace.resource.verb()` and take one argument: the ID, key or query alone, or an options object (`<namespace>.request` is raw HTTP and positional). Lists return arrays; a note says when `limit` cut one. A wrong method, option or argument fails with the valid ones.";

const DISCOVER: &str = "Result fields cannot be guessed (a wrong name is undefined, not an error): before using them or writing, read `await sdk.describe(\"<namespace>.<group>\")` (or \"<namespace>\"). Read a listed doc topic, `sdk.docs(\"<topic>\")`, before writing with its namespace or using a library. Find: sdk.search(\"<words>\"), sdk.list().";

fn doc_topics(namespace: &Namespace) -> String {
    if namespace.docs.is_empty() {
        return String::new();
    }
    let ids: Vec<&str> = namespace.docs.iter().map(|t| t.id.as_str()).collect();
    format!("docs: {}", ids.join(", "))
}

/// `configured` names the extension namespaces (and `mcp`) of the conversation.
pub fn description(configured: &[String], registry: &Registry) -> Result<String, String> {
    let codes: Vec<&str> = HostErrorCode::ALL.iter().map(|c| c.as_str()).collect();
    let rules = format!(
        "Rules: await every call; one still running at the end is stopped (a write may still take effect). Call methods directly, `files.read(path)`: an aliased or passed method (`paths.map(files.read)`) cannot be scanned and is approved as destructive. The script is approved by its highest-risk call, and each call is checked when it runs: a refused one throws DENIED. Failures throw with e.code ({}); uncaught, one is reported with its code and line, so catch only to continue; a 401 ends the run. Finished calls stay done when a run fails, times out or is cancelled: check the result's Created/Updated/Deleted lines before rerunning. Filter early (queries, `fields`, `limit`), then in code.",
        codes.join(", ")
    );
    let output = format!(
        "Output: text as is, an array of objects as a table, other values as compact JSON. Cut with a note past {},{:03} characters per string, {PRINT_ROWS} items or {{{{limit:print.value}}}}: print the fields you need.",
        PRINT_STRING_CHARS / 1000,
        PRINT_STRING_CHARS % 1000
    );
    let limits = format!(
        "Limits per run: {SCRIPT_MAX_SDK_CALLS} SDK calls, {{{{limit:script.output}}}} printed output (the rest is truncated), {{{{limit:script.memory}}}} memory. For larger results, `artifacts.write` a file: artifacts persist across runs and the result names their folder for Read."
    );

    let active: Vec<&Namespace> = registry
        .namespaces
        .iter()
        .filter(|n| {
            (n.extension.is_none() && !n.listed_when_configured) || configured.contains(&n.id)
        })
        .collect();
    let listed: Vec<&Namespace> = active
        .iter()
        .copied()
        .filter(|n| n.id != "sdk" && n.id != "libraries")
        .collect();
    let libraries = active.iter().find(|n| n.id == "libraries");

    let mut lines = vec![
        INTRO.to_string(),
        CONVENTIONS.to_string(),
        rules,
        output,
        limits,
    ];
    for namespace in &listed {
        let attributed = namespace
            .attribution()
            .map(|a| format!(" ({a})"))
            .unwrap_or_default();
        lines.extend(
            namespace
                .rules
                .iter()
                .map(|rule| format!("{}{attributed}: {rule}", namespace.id)),
        );
    }
    let namespaces: Vec<String> = listed
        .iter()
        .map(|n| {
            let prefix = n
                .attribution()
                .map(|a| format!("{a}: "))
                .unwrap_or_default();
            let parts = [format!("{prefix}{}", n.summary), doc_topics(n)];
            let parts: Vec<&str> = parts
                .iter()
                .map(String::as_str)
                .filter(|p| !p.is_empty())
                .collect();
            format!("{} ({})", n.id, parts.join("; "))
        })
        .collect();
    lines.push(format!("Namespaces: {}.", namespaces.join("; ")));
    if let Some(libraries) = libraries {
        let topics = doc_topics(libraries);
        let topics = if topics.is_empty() {
            topics
        } else {
            format!(" ({topics})")
        };
        lines.push(format!("Libraries: {}{topics}.", libraries.summary));
    }
    lines.push(DISCOVER.to_string());
    render_limits(&lines.join("\n"), &registry.limits)
}
