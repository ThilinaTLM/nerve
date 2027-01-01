//! Mention chips: which `@…` tokens the composer shows as chips, ported
//! from the web's `recognizeMentions` (`composer-mention-chips.ts`). The
//! prompt keeps the `@…` text; only the display changes.

use std::ops::Range;

use super::completion::quoted_mention_end;
use crate::files::paths::is_windows_drive_root;

/// What a mention points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MentionKind {
    File,
    Directory,
    Image,
    Repository,
    Worktree,
    PullRequest,
    Issue,
    Skill,
    Tool,
    AgentProfile,
    LaunchDefinition,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mention {
    /// Byte range of the token, `@` and quotes included, trailing punctuation
    /// excluded.
    pub range: Range<usize>,
    pub kind: MentionKind,
    /// The chip text: a base name, `#12`, a repository's folder, a skill name.
    pub label: String,
    /// The full token body (path or URL).
    pub title: String,
}

const IMAGE_EXTENSIONS: [&str; 9] = [
    "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif", "heic",
];

/// The daemon may run on Windows whatever this client runs on.
const SEPARATORS: [char; 2] = ['/', '\\'];

/// Mention tokens in `text`: `@` at the start or after whitespace, up to
/// whitespace, with trailing sentence punctuation left outside, or up to the
/// closing quote of `"@a path"`. Bare `@word`, emails and mid-word `@` never
/// match.
pub fn recognize_mentions(text: &str) -> Vec<Mention> {
    let mut found = Vec::new();
    let mut previous_space = true;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c.is_whitespace() {
            previous_space = true;
            continue;
        }
        if previous_space
            && c == '"'
            && let Some(end) = quoted_mention_end(text, i)
        {
            previous_space = false;
            while chars.next_if(|&(j, _)| j < end).is_some() {}
            let body = text[i + 2..end - 1].replace("\\\"", "\"");
            if let Some((kind, label)) = recognize_body(&body, true) {
                found.push(Mention {
                    range: i..end,
                    kind,
                    label,
                    title: body,
                });
            }
            continue;
        }
        if !(previous_space && c == '@') {
            previous_space = false;
            continue;
        }
        previous_space = false;
        let start = i + 1;
        let mut end = start;
        while let Some(&(j, c)) = chars.peek() {
            if c.is_whitespace() {
                break;
            }
            end = j + c.len_utf8();
            chars.next();
        }
        let body = text[start..end].trim_end_matches(|c: char| ".,;:!?)]}'\"".contains(c));
        if body.is_empty() {
            continue;
        }
        if let Some((kind, label)) = recognize_body(body, false) {
            found.push(Mention {
                range: i..start + body.len(),
                kind,
                label,
                title: body.to_string(),
            });
        }
    }
    found
}

/// A path inside the repository at `repo` (`.` for the project root) as the
/// project-relative path the prompt mentions.
pub fn project_relative(repo: &str, path: &str) -> String {
    let repo = repo.trim_matches('/');
    if repo.is_empty() || repo == "." {
        path.to_string()
    } else if path.is_empty() {
        repo.to_string()
    } else {
        format!("{repo}/{path}")
    }
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Whether the characters of `body` can be a path. Free text is not one, so
/// an unquoted path keeps to common characters, unless it starts like a
/// Windows path: nothing else does, and `C:\Users\…` may hold any name.
fn is_path(body: &str, quoted: bool) -> bool {
    let windows = is_windows_drive_root(body) || body.starts_with(r"\\");
    let path = if windows { &body[2..] } else { body };
    let allowed = |c: char| {
        if windows {
            !c.is_control() && !"<>:\"|*".contains(c)
        } else if quoted {
            !c.is_control()
        } else {
            c.is_alphanumeric() || "_.~+/\\-".contains(c)
        }
    };
    path.chars().all(allowed) && !path.replace('\\', "/").contains("//")
}

fn recognize_body(body: &str, quoted: bool) -> Option<(MentionKind, String)> {
    // skill:name, tool:name, agent:name, launch:name
    if let Some((prefix, name)) = body.split_once(':') {
        let kind = match prefix {
            "skill" => Some(MentionKind::Skill),
            "tool" => Some(MentionKind::Tool),
            "agent" => Some(MentionKind::AgentProfile),
            "launch" => Some(MentionKind::LaunchDefinition),
            _ => None,
        };
        if let Some(kind) = kind
            && name.starts_with(is_word)
            && name.chars().all(|c| is_word(c) || ".:/-".contains(c))
        {
            return Some((kind, name.to_string()));
        }
        // repo:apps/web, worktree:.nerve/worktrees/fix, repo:./
        let folder = match prefix {
            "repo" => Some(MentionKind::Repository),
            "worktree" => Some(MentionKind::Worktree),
            _ => None,
        };
        if let Some(kind) = folder {
            return match name
                .split(SEPARATORS)
                .rfind(|segment| !segment.is_empty())?
            {
                "." => Some((kind, "Project folder".to_string())),
                ".." => None,
                folder => Some((kind, folder.to_string())),
            };
        }
        // pr:12, issue:12
        let numbered = match prefix {
            "pr" => Some(MentionKind::PullRequest),
            "issue" => Some(MentionKind::Issue),
            _ => None,
        };
        if let Some(kind) = numbered
            && !name.is_empty()
            && name.chars().all(|c| c.is_ascii_digit())
        {
            return Some((kind, format!("#{name}")));
        }
    }
    if let Some(rest) = body.strip_prefix("https://github.com/") {
        let parts: Vec<&str> = rest.trim_end_matches('/').split('/').collect();
        let name_ok = |s: &str| !s.is_empty() && s.chars().all(|c| is_word(c) || ".-".contains(c));
        if let [owner, repo, kind, number] = parts[..]
            && name_ok(owner)
            && name_ok(repo)
            && !number.is_empty()
            && number.chars().all(|c| c.is_ascii_digit())
        {
            let kind = match kind {
                "pull" => MentionKind::PullRequest,
                "issues" => MentionKind::Issue,
                _ => return None,
            };
            return Some((kind, format!("#{number}")));
        }
        return None;
    }
    if !is_path(body, quoted) {
        return None;
    }
    let base = body.split(SEPARATORS).rfind(|s| !s.is_empty())?;
    if base == "." || base == ".." {
        return None;
    }
    if body.ends_with(SEPARATORS) {
        return Some((MentionKind::Directory, base.to_string()));
    }
    let extension = base.rsplit_once('.').map(|(_, ext)| ext);
    // A bare name needs a file extension (`@main.rs`, not `@alice`).
    let has_extension = extension.is_some_and(|ext| {
        (1..=8).contains(&ext.len())
            && ext.starts_with(|c: char| c.is_ascii_alphabetic())
            && ext.chars().all(|c| c.is_ascii_alphanumeric())
    });
    if !body.contains(SEPARATORS) && !has_extension {
        return None;
    }
    if !base.chars().any(char::is_alphanumeric) {
        return None;
    }
    let image =
        extension.is_some_and(|ext| IMAGE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()));
    let kind = if image {
        MentionKind::Image
    } else {
        MentionKind::File
    };
    Some((kind, base.to_string()))
}

#[cfg(test)]
#[path = "tests/mentions.rs"]
mod tests;
