//! Git decorations for the file tree: badge, tone and dimming per path, and
//! a folder's tone from its most important child. Ported from the web's
//! `file-git-status.ts`.

use std::collections::HashMap;

use super::paths::parent_path;

/// One file's status as `git.project.files.status.get` reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileStatus {
    /// Project-relative; a collapsed untracked or ignored folder may end in `/`.
    pub path: String,
    /// Status codes of the index and the working tree: `M A D R C U ? !` or space.
    pub index: char,
    pub worktree: char,
    pub untracked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Info,
    Success,
    Warning,
    Destructive,
}

impl Tone {
    fn priority(self) -> u8 {
        match self {
            Tone::Destructive => 4,
            Tone::Warning => 3,
            Tone::Success => 2,
            Tone::Info => 1,
            Tone::Neutral => 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decoration {
    /// The badge letter; empty for none (ignored paths).
    pub label: &'static str,
    pub title: String,
    pub tone: Tone,
    /// Ignored paths recede in the tree.
    pub ignored: bool,
}

fn decoration(label: &'static str, title: &str, tone: Tone) -> Decoration {
    Decoration {
        label,
        title: title.to_string(),
        tone,
        ignored: false,
    }
}

fn ignored(title: &str) -> Decoration {
    Decoration {
        label: "",
        title: title.to_string(),
        tone: Tone::Neutral,
        ignored: true,
    }
}

/// The decoration of one file; `None` for unchanged files.
pub fn file_decoration(file: &FileStatus) -> Option<Decoration> {
    let (index, worktree) = (file.index, file.worktree);
    if index == '!' || worktree == '!' {
        return Some(ignored("Ignored by Git"));
    }
    let conflicted = index == 'U'
        || worktree == 'U'
        || (index == 'A' && worktree == 'A')
        || (index == 'D' && worktree != ' ')
        || (worktree == 'D' && index != ' ');
    if conflicted {
        return Some(decoration("!", "Git conflict", Tone::Destructive));
    }
    if index == 'D' || worktree == 'D' {
        return Some(decoration("D", "Deleted", Tone::Destructive));
    }
    if file.untracked {
        return Some(decoration("U", "Untracked", Tone::Success));
    }
    if index == 'A' || worktree == 'A' {
        return Some(decoration("A", "Added", Tone::Success));
    }
    if matches!(index, 'R' | 'C') || matches!(worktree, 'R' | 'C') {
        return Some(decoration("R", "Renamed", Tone::Info));
    }
    if index == 'M' || worktree == 'M' {
        return Some(decoration("M", "Modified", Tone::Warning));
    }
    None
}

/// Decorations by path, with each folder taking the tone of its most
/// important changed descendant.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Decorations(HashMap<String, Decoration>);

impl Decorations {
    pub fn index(files: &[FileStatus]) -> Self {
        let mut map: HashMap<String, Decoration> = HashMap::new();
        for file in files {
            let Some(decoration) = file_decoration(file) else {
                continue;
            };
            let path = file.path.trim_end_matches('/').to_string();
            // An ignored path says nothing about its ancestors (`.nerve/*` is
            // ignored while `.nerve/skills` is tracked): only status tones
            // propagate up.
            let mut directory = if decoration.tone == Tone::Neutral {
                ""
            } else {
                parent_path(&path)
            }
            .to_string();
            let inherited = Decoration {
                title: format!("Contains {} files", decoration.title.to_lowercase()),
                ..decoration.clone()
            };
            map.insert(path, decoration.clone());
            while !directory.is_empty() {
                let replace = map
                    .get(&directory)
                    .is_none_or(|current| decoration.tone.priority() > current.tone.priority());
                if replace {
                    map.insert(directory.clone(), inherited.clone());
                }
                directory = parent_path(&directory).to_string();
            }
        }
        Self(map)
    }

    /// The decoration to show for `path`, including what an ignored folder
    /// passes down to its contents and the `.git` metadata folder.
    pub fn get(&self, path: &str) -> Option<Decoration> {
        if let Some(exact) = self.0.get(path) {
            return Some(exact.clone());
        }
        if path == ".git" || path.starts_with(".git/") {
            return Some(ignored("Git metadata"));
        }
        let mut directory = parent_path(path);
        while !directory.is_empty() {
            if let Some(inherited) = self.0.get(directory).filter(|d| d.ignored) {
                return Some(inherited.clone());
            }
            directory = parent_path(directory);
        }
        None
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Whether the tree dims an entry. The listing's `ignored` flag (the
/// daemon's ignore rules) is authoritative; the decoration fills in when the
/// listing could not evaluate them.
pub fn is_entry_dimmed(listing_ignored: Option<bool>, decoration: Option<&Decoration>) -> bool {
    listing_ignored.unwrap_or_else(|| decoration.is_some_and(|d| d.ignored))
}

/// The note shown when Git could not read some repositories, from their
/// `(repo, message)` pairs.
pub fn describe_status_errors(errors: &[(String, String)]) -> Option<String> {
    let ((repo, message), rest) = errors.split_first()?;
    let repo = if repo == "." {
        "the project repository"
    } else {
        repo
    };
    let more = if rest.is_empty() {
        String::new()
    } else {
        format!(" (+{} more)", rest.len())
    };
    Some(format!(
        "Git status is incomplete for {repo}: {message}{more}"
    ))
}

pub fn describe_status_failure(error: &str) -> String {
    format!("Git status could not be refreshed ({error}). Showing the last known status.")
}

#[cfg(test)]
#[path = "tests/git_status.rs"]
mod tests;
