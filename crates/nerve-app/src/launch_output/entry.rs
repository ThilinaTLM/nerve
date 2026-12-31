//! Which centre tab a run belongs to, and which run a tab shows: ports of
//! the web's `launchEntryIdentity` (`domain/workspace/launch-entry-identity.ts`)
//! and `runForLaunchEntry` (`state/launch-tabs.svelte.ts`).

use crate::launches::types::LaunchRecord;

/// `encodeURIComponent`.
fn encode_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The tab a run belongs to: its saved launch (portable ids are only unique
/// within their project), else its restart chain, else itself.
pub fn entry_id(run: &LaunchRecord) -> String {
    match (&run.definition_id, &run.project_id) {
        (Some(definition), Some(project)) => format!(
            "definition:{}:{}",
            encode_component(project),
            encode_component(definition)
        ),
        _ => run
            .restart_root_launch_id
            .clone()
            .unwrap_or_else(|| run.id.clone()),
    }
}

/// Every run of `entry`, newest first.
pub fn entry_runs<'a>(runs: &'a [LaunchRecord], entry: &str) -> Vec<&'a LaunchRecord> {
    let mut found: Vec<&LaunchRecord> = runs.iter().filter(|r| entry_id(r) == entry).collect();
    found.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    found
}

/// The run a tab shows: the selected one while it exists, else the newest.
pub fn shown_run<'a>(
    runs: &'a [LaunchRecord],
    entry: &str,
    selected: Option<&str>,
) -> Option<&'a LaunchRecord> {
    let found = entry_runs(runs, entry);
    found
        .iter()
        .find(|r| Some(r.id.as_str()) == selected)
        .or(found.first())
        .copied()
}

/// What a tab opened on `run` keeps selected: nothing for the entry's newest
/// run, so the tab moves on with a restart, else that run.
pub fn selection(runs: &[LaunchRecord], run: &LaunchRecord) -> Option<String> {
    entry_runs(runs, &entry_id(run))
        .iter()
        .any(|other| other.id != run.id && other.started_at > run.started_at)
        .then(|| run.id.clone())
}

#[cfg(test)]
#[path = "tests/entry.rs"]
mod tests;
