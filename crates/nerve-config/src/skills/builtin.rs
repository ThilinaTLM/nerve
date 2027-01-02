//! The skills shipped with Nerve and the `{{skill:name}}` placeholder.

use std::path::{Path, PathBuf};

use super::loader::{Skill, load_skills};
use crate::error::{ConfigError, Result};

pub const BUILTIN_SKILL_NAMES: [&str; 4] = [
    "agentify",
    "configure-nerve",
    "prompt-engineering",
    "skillsmith",
];

/// Loads the catalog under `root`; any problem is a packaging error that stops startup.
pub fn load_builtin_skills(root: &Path) -> Result<Vec<Skill>> {
    let loaded = load_skills(&[root.to_path_buf()]);
    let invalid = |detail: String| {
        ConfigError::msg(format!("Invalid built-in Nerve skill catalog: {detail}"))
    };
    if !loaded.diagnostics.is_empty() {
        let detail: Vec<String> = loaded
            .diagnostics
            .iter()
            .map(|d| format!("{}: {}", d.path.display(), d.message))
            .collect();
        return Err(invalid(detail.join("; ")));
    }
    let mut skills = loaded.skills;
    skills.sort_by(|a, b| nerve_compat::order::locale_compare(&a.name, &b.name));
    let names: Vec<&str> = skills.iter().map(|skill| skill.name.as_str()).collect();
    if names.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(invalid("duplicate names".to_owned()));
    }
    if names != BUILTIN_SKILL_NAMES {
        let found = if names.is_empty() {
            "none".to_owned()
        } else {
            names.join(", ")
        };
        return Err(invalid(format!(
            "expected {}, found {found}",
            BUILTIN_SKILL_NAMES.join(", ")
        )));
    }
    Ok(skills)
}

fn is_skill_name(name: &str) -> bool {
    name.split('-').all(|part| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    })
}

/// A bundled skill's `SKILL.md`.
pub fn builtin_skill_path(root: &Path, name: &str) -> Option<PathBuf> {
    let path = root.join(name).join("SKILL.md");
    (is_skill_name(name) && path.exists()).then_some(path)
}

/// Replaces `{{skill:name}}` by the skill's path; unknown names stay.
pub fn resolve_skill_placeholders(root: &Path, text: &str) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("{{skill:") {
        let tail = &rest[start + 8..];
        let found = tail
            .find(['{', '}'])
            .filter(|&end| end > 0 && tail[end..].starts_with("}}"));
        let path =
            found.and_then(|end| builtin_skill_path(root, &tail[..end]).map(|path| (end, path)));
        match path {
            Some((end, path)) => {
                result.push_str(&rest[..start]);
                result.push_str(&path.to_string_lossy());
                rest = &tail[end + 2..];
            }
            None => {
                result.push_str(&rest[..start + 1]);
                rest = &rest[start + 1..];
            }
        }
    }
    result.push_str(rest);
    result
}

#[cfg(test)]
#[path = "tests/builtin.rs"]
mod tests;
