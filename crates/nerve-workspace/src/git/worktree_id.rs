//! Names of the folders under `.worktrees/`.

pub const WORKTREES_DIRECTORY: &str = ".worktrees";
const MAX_LENGTH: usize = 100;

fn trim_edges(text: &str) -> &str {
    text.trim_matches(['-', '.'])
}

/// Lowercase; runs outside `[a-z0-9._-]` become `-`; no `-` or `.` at the ends.
pub fn worktree_slug(text: &str) -> String {
    let lower = nerve_compat::text::to_lower_case(nerve_compat::text::trim(text));
    let mut slug = String::new();
    let mut replaced = false;
    for c in lower.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-') {
            slug.push(c);
            replaced = false;
        } else if !replaced {
            slug.push('-');
            replaced = true;
        }
    }
    let slug = trim_edges(&slug);
    trim_edges(&slug[..slug.len().min(MAX_LENGTH)]).to_string()
}

/// The default id of a branch; projects with several repositories prefix theirs.
pub fn worktree_id_from_branch(branch: &str, repo_name: &str, multi_repo: bool) -> String {
    let base = worktree_slug(branch);
    if base.is_empty() || !multi_repo {
        return base;
    }
    let prefix = worktree_slug(repo_name);
    if prefix.is_empty() {
        base
    } else {
        worktree_slug(&format!("{prefix}-{base}"))
    }
}

pub fn is_valid_worktree_id(id: &str) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    id.len() <= MAX_LENGTH
        && id.starts_with(plain)
        && !id.ends_with('.')
        && id.chars().all(|c| plain(c) || matches!(c, '.' | '_' | '-'))
}

#[cfg(test)]
#[path = "tests/worktree_id.rs"]
mod tests;
