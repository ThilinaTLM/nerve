//! The ignore files every discovery honours, with gitignore semantics, case-insensitively.

use std::path::Path;

use ignore::gitignore::{Gitignore, GitignoreBuilder};

pub const IGNORE_FILE_NAMES: [&str; 3] = [".gitignore", ".ignore", ".fdignore"];

/// The pattern of one line, anchored below `prefix`; `None` for blank lines and comments.
pub fn prefix_pattern(line: &str, prefix: &str) -> Option<String> {
    let trimmed = nerve_compat::text::trim(line);
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let (negated, pattern) = match line.strip_prefix('!') {
        Some(rest) => (true, rest),
        None if line.starts_with("\\!") => (false, &line[1..]),
        None => (false, line),
    };
    let pattern = pattern.strip_prefix('/').unwrap_or(pattern);
    let negation = if negated { "!" } else { "" };
    Some(format!("{negation}{prefix}{pattern}"))
}

/// Patterns accumulated down a tree.
#[derive(Default)]
pub struct IgnoreRules {
    patterns: Vec<String>,
    matcher: Option<Gitignore>,
}

impl IgnoreRules {
    pub fn add(&mut self, content: &str, prefix: &str) {
        let before = self.patterns.len();
        self.patterns.extend(
            content
                .split('\n')
                .map(|line| line.strip_suffix('\r').unwrap_or(line))
                .filter_map(|line| prefix_pattern(line, prefix)),
        );
        if self.patterns.len() == before {
            return;
        }
        let mut builder = GitignoreBuilder::new("");
        // Setting the option cannot fail; an unparsable pattern matches nothing.
        let _ = builder.case_insensitive(true);
        for pattern in &self.patterns {
            let _ = builder.add_line(None, pattern);
        }
        self.matcher = builder.build().ok();
    }

    /// `relative` is `/`-separated; a directory ends with `/`. An ignored parent ignores all
    /// that is below it.
    pub fn ignores(&self, relative: &str) -> bool {
        let Some(matcher) = &self.matcher else {
            return false;
        };
        let is_dir = relative.ends_with('/');
        let path = relative.trim_end_matches('/');
        let parents = path.match_indices('/').map(|(at, _)| (&path[..at], true));
        parents
            .chain([(path, is_dir)])
            .any(|(part, dir)| matcher.matched(Path::new(part), dir).is_ignore())
    }
}
