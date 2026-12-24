use std::path::PathBuf;
use std::time::Instant;

use super::model::{ChangeNotice, DEFAULT_QUIET, PendingChange};

pub(crate) fn merge_trigger(
    pending: &mut Option<PendingChange>,
    cause: &str,
    path: Option<PathBuf>,
    full: bool,
    now: Instant,
) -> bool {
    let Some(change) = pending else {
        *pending = Some(PendingChange::new(cause.to_string(), path, full, now));
        return false;
    };
    if !change.causes.iter().any(|existing| existing == cause) {
        change.causes.push(cause.to_string());
    }
    if let Some(path) = path
        && !change.paths.contains(&path)
    {
        change.paths.push(path);
    }
    change.full_refresh_required |= full;
    change.quiet_deadline = now + DEFAULT_QUIET;
    true
}

pub(crate) fn is_due(change: &PendingChange, now: Instant) -> bool {
    now >= change.quiet_deadline || now >= change.maximum_deadline
}

pub(crate) fn notice(
    scope_id: String,
    generation: u64,
    change: PendingChange,
    maximum_paths: usize,
) -> ChangeNotice {
    let truncated = change.paths.len() > maximum_paths;
    ChangeNotice {
        scope_id,
        generation,
        causes: change.causes,
        paths: change
            .paths
            .into_iter()
            .take(maximum_paths)
            .map(|path| path.to_string_lossy().into_owned())
            .collect(),
        full_refresh_required: change.full_refresh_required || truncated,
    }
}

#[cfg(test)]
#[path = "tests/pipeline.rs"]
mod tests;
