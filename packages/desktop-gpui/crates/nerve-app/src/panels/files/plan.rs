//! What file operations do, decided without touching anything: where a drop
//! lands, what copies are named, which names are valid. Ports of the web's
//! `file-explorer-paths.ts` (`planDrop`, `validateEntryName`) and
//! `file-explorer-operations.svelte.ts` (`planCopyNames`).

use std::collections::HashSet;

use crate::files::paths::{
    base_name, duplicate_name, is_same_or_descendant, join_path, parent_path,
};

/// One entry going somewhere: `from` to `to`, project-relative.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathPair {
    pub from: String,
    pub to: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropMode {
    Move,
    Copy,
}

/// Validates dropping `sources` into the folder `target` (`""` is the root)
/// and names the moves. Dropping a folder into itself or below is refused;
/// entries already in `target` are skipped for moves (copies get a new name
/// from [`plan_copy_names`] instead).
pub fn plan_drop(
    sources: &[String],
    target: &str,
    mode: DropMode,
) -> Result<Vec<PathPair>, String> {
    let mut pairs = Vec::new();
    let mut seen = HashSet::new();
    for source in sources {
        if source.is_empty() {
            return Err("Cannot move the root.".into());
        }
        // The target is a folder, so being at or under a source means the
        // source is a folder too.
        if is_same_or_descendant(target, source) {
            return Err("Cannot drop a folder into itself.".into());
        }
        if mode == DropMode::Move && parent_path(source) == target {
            continue;
        }
        let to = join_path(target, base_name(source));
        if !seen.insert(to.clone()) {
            return Err("Two items would have the same name.".into());
        }
        pairs.push(PathPair {
            from: source.clone(),
            to,
        });
    }
    if pairs.is_empty() {
        return Err("Already in that folder.".into());
    }
    Ok(pairs)
}

/// Destinations for copying `sources` (`(path, is_dir)`) into `target`,
/// renaming what collides with `taken` (the names already there, which grows
/// as copies are named).
pub fn plan_copy_names(
    sources: &[(String, bool)],
    target: &str,
    taken: &mut HashSet<String>,
) -> Vec<PathPair> {
    sources
        .iter()
        .map(|(path, is_dir)| {
            let name = base_name(path);
            let unique = if taken.contains(name) {
                duplicate_name(name, *is_dir, taken)
            } else {
                name.to_string()
            };
            taken.insert(unique.clone());
            PathPair {
                from: path.clone(),
                to: join_path(target, &unique),
            }
        })
        .collect()
}

/// Why `name` cannot name an entry among `siblings`, if it cannot. `current`
/// is the name being replaced, which may stay.
pub fn validate_name(
    name: &str,
    siblings: &HashSet<String>,
    current: Option<&str>,
) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return Some("Enter a name.".into());
    }
    if name == "." || name == ".." {
        return Some("That name is not allowed.".into());
    }
    if name.contains(['/', '\\']) {
        return Some("Names cannot contain slashes.".into());
    }
    if Some(name) != current && siblings.contains(name) {
        return Some(format!("“{name}” already exists here."));
    }
    None
}

/// The confirmation text for removing `names`.
pub fn delete_prompt(names: &[&str], permanent: bool) -> (String, String, String) {
    let subject = match names {
        [one] => format!("“{one}”"),
        many => format!("{} items", many.len()),
    };
    if permanent {
        (
            "Delete permanently?".into(),
            format!("{subject} will be permanently deleted. This cannot be undone."),
            "Delete".into(),
        )
    } else {
        (
            "Move to trash?".into(),
            format!("{subject} will be moved to the trash and may be recoverable there."),
            "Move to Trash".into(),
        )
    }
}

/// Whether removing `count` items asks first: a single item goes straight to
/// the trash, several confirm.
pub fn needs_delete_confirmation(count: usize) -> bool {
    count > 1
}

#[cfg(test)]
#[path = "tests/plan.rs"]
mod tests;
