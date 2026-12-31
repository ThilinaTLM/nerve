use gix::ObjectId;
use gix::bstr::ByteSlice;

use super::error::{ErrorKind, GitReadError};
use super::model::Ancestry;

pub fn check(path: &str, ancestor: &str, descendant: &str) -> Result<Ancestry, GitReadError> {
    let repo = gix::open(path).map_err(|error| GitReadError::from_gix("open repository", error))?;
    let ancestor = repo
        .rev_parse_single(ancestor)
        .map_err(|error| GitReadError::from_gix("resolve ancestor", error))?;
    let descendant = repo
        .rev_parse_single(descendant)
        .map_err(|error| GitReadError::from_gix("resolve descendant", error))?;
    let is_ancestor = match repo.merge_base(ancestor, descendant) {
        Ok(merge_base) => merge_base == Some(ancestor),
        Err(error) => return Err(GitReadError::from_gix("compute merge base", error)),
    };
    Ok(Ancestry {
        ancestor_oid: ancestor.to_string(),
        descendant_oid: descendant.to_string(),
        is_ancestor,
    })
}

/// Whether the current branch had commits of its own and they are all in `base`.
///
/// A branch merged by fast-forward and a new branch that `base` has moved past
/// look the same in the commit graph, so the branch's reflog must show that a
/// commit was made on it. Without that evidence (an expired reflog, a branch
/// made elsewhere) the answer is no: a merged branch may be offered for removal.
pub fn is_merged(path: &str, base: &str) -> Result<bool, GitReadError> {
    let repo = gix::open(path).map_err(|error| GitReadError::from_gix("open repository", error))?;
    let head = repo
        .head_id()
        .map_err(|error| GitReadError::from_gix("resolve HEAD", error))?
        .detach();
    let base = repo
        .rev_parse_single(base)
        .map_err(|error| GitReadError::from_gix("resolve base", error))?
        .detach();
    // An error here is mostly an unrelated history or a pruned commit.
    let contains = |tip: ObjectId, commit: ObjectId| {
        tip == commit
            || repo
                .merge_base(commit, tip)
                .is_ok_and(|found| found.is_some_and(|id| id == commit))
    };
    if !contains(base, head) {
        return Ok(false);
    }
    let Some(branch) = repo
        .head_ref()
        .map_err(|error| GitReadError::from_gix("read HEAD", error))?
    else {
        return Ok(false);
    };
    let mut log = branch.log_iter();
    let Some(entries) = log
        .rev()
        .map_err(|error| GitReadError::from_gix("open branch reflog", error))?
    else {
        return Ok(false);
    };
    for entry in entries {
        let entry = entry.map_err(|error| GitReadError::from_gix("read branch reflog", error))?;
        let message = entry.message.to_str_lossy();
        // Older entries belong to an earlier use of the name (`switch -C`).
        if message.starts_with("branch: Reset to ") {
            return Ok(false);
        }
        // A commit that a reset dropped is no longer the branch's work.
        if made_commit(&message, entry.new_oid) && contains(head, entry.new_oid) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether a branch's reflog entry, which moved it to `new`, recorded a commit
/// made on it, rather than a move to a commit that already existed.
fn made_commit(message: &str, new: ObjectId) -> bool {
    let Some((action, detail)) = message.split_once(": ") else {
        return false;
    };
    // `commit (amend)`, `commit (merge)` and others.
    if action == "commit" || action.starts_with("commit (") {
        return true;
    }
    if matches!(action, "cherry-pick" | "revert" | "am") {
        return detail != "fast-forward";
    }
    // `rebase (finish): refs/heads/x onto <id>`, also from `pull --rebase`.
    if detail.starts_with("refs/heads/")
        && let Some((_, onto)) = detail.rsplit_once(" onto ")
    {
        return ObjectId::from_hex(onto.trim_end().as_bytes()).is_ok_and(|onto| onto != new);
    }
    // `merge` and `pull`, when they did not fast-forward.
    detail.starts_with("Merge made by ")
}

pub fn validate_branch_name(name: &str) -> Result<bool, GitReadError> {
    if name.is_empty() {
        return Ok(false);
    }
    let full_name = format!("refs/heads/{name}");
    Ok(gix::validate::reference::branch_name(full_name.as_bytes().as_bstr()).is_ok())
}

pub fn resolve_revision(path: &str, revision: &str) -> Result<String, GitReadError> {
    if revision.is_empty() {
        return Err(GitReadError::new(
            ErrorKind::InvalidInput,
            "revision must not be empty",
        ));
    }
    let repo = gix::open(path).map_err(|error| GitReadError::from_gix("open repository", error))?;
    repo.rev_parse_single(revision)
        .map(|id| id.to_string())
        .map_err(|error| GitReadError::from_gix("resolve revision", error))
}

#[cfg(test)]
#[path = "tests/ancestry.rs"]
mod tests;
