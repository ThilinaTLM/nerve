//! What a shell command line does, as far as its text tells. The label is shown on approval
//! cards and classifies `bash` calls; a command it cannot read counts as `command`.

mod blocked;
mod git;
mod parser;
mod wrappers;

pub use git::is_read_only_git_invocation;

use std::sync::LazyLock;

use nerve_compat::regex::Regex;
use nerve_compat::text;
use serde::Serialize;

use crate::compat_js::{PolicyHost, ShellEntry};
use parser::{
    extract_segments, has_command_substitution, has_unlabellable_syntax, has_unsafe_constructs,
    has_unsafe_redirects, split_command_lines,
};
use wrappers::{
    normalize_command_name, strip_env_assignments, unwrap_command_tokens, xargs_command_index,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ShellRisk {
    Read,
    Command,
    Destructive,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentAssessment {
    pub tokens: Vec<String>,
    pub normalized_tokens: Vec<String>,
    pub risk: ShellRisk,
    pub reason: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShellAssessment {
    pub risk: ShellRisk,
    pub summary: &'static str,
    pub segments: Vec<SegmentAssessment>,
    pub supported: bool,
}

const READ_ONLY_ROOTS: &[&str] = &[
    "cat", "df", "du", "fd", "file", "find", "grep", "head", "ls", "printf", "ps", "pwd", "rg",
    "stat", "tail", "test", "true", "false", "wc", "which",
];

const DANGEROUS: &str = r"(^|\s)(rm\s+-rf|sudo|mkfs|dd\s+if=|chmod\s+-R|chown\s+-R|git\s+reset\s+--hard|git\s+clean\s+-fd|docker\s+system\s+prune|kubectl\s+delete)(\s|$)";

fn has_dangerous_pattern(command: &str) -> bool {
    static PATTERN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(DANGEROUS).expect("the pattern is valid"));
    PATTERN.find(command).is_some()
}

fn is_read_only_segment(tokens: &[String]) -> bool {
    let normalized = unwrap_command_tokens(strip_env_assignments(tokens));
    if normalized.is_empty() || blocked::is_blocked_segment(tokens) {
        return false;
    }
    match normalize_command_name(&normalized[0]) {
        "git" => is_read_only_git_invocation(normalized),
        "xargs" => xargs_command_index(normalized)
            .is_some_and(|index| is_read_only_segment(&normalized[index..])),
        root => READ_ONLY_ROOTS.contains(&root),
    }
}

/// A parse that fails or takes too long makes the command unsupported.
pub fn assess_shell_command(host: &PolicyHost, command: &str) -> ShellAssessment {
    if text::trim(command).is_empty() {
        return unsupported("Empty commands are not treated as read-only.");
    }
    if has_dangerous_pattern(command) {
        return ShellAssessment {
            risk: ShellRisk::Destructive,
            summary: "The command contains a known destructive operation.",
            segments: Vec::new(),
            supported: true,
        };
    }
    let lines = split_command_lines(command);
    // The joined lines too: a quote in a comment misleads the check of the raw text.
    if has_command_substitution(command) || has_command_substitution(&lines.join("\n")) {
        return unsupported("Command substitution requires approval.");
    }
    let Some(entries) = parse_lines(host, &lines).filter(|entries| !entries.is_empty()) else {
        return unsupported("The shell command could not be parsed safely.");
    };
    if has_unsafe_constructs(&entries)
        || has_unsafe_redirects(&entries)
        || has_unlabellable_syntax(&entries)
    {
        return unsupported("The command uses mutating or unsupported shell syntax.");
    }
    let segments: Vec<_> = extract_segments(&entries)
        .into_iter()
        .map(|tokens| {
            let read_only = is_read_only_segment(&tokens);
            SegmentAssessment {
                normalized_tokens: unwrap_command_tokens(strip_env_assignments(&tokens)).to_vec(),
                risk: if read_only {
                    ShellRisk::Read
                } else {
                    ShellRisk::Command
                },
                reason: if read_only {
                    "Known read-only command segment."
                } else {
                    "The command segment may have side effects."
                },
                tokens,
            }
        })
        .collect();
    let read_only = !segments.is_empty()
        && segments
            .iter()
            .all(|segment| segment.risk == ShellRisk::Read);
    ShellAssessment {
        risk: if read_only {
            ShellRisk::Read
        } else {
            ShellRisk::Command
        },
        summary: if read_only {
            "Every command segment is known read-only."
        } else {
            "At least one command segment may have side effects."
        },
        segments,
        supported: true,
    }
}

/// Each line is parsed alone, with `;` between them.
fn parse_lines(host: &PolicyHost, lines: &[String]) -> Option<Vec<ShellEntry>> {
    let mut entries = Vec::new();
    for line in lines {
        let parsed = host.shell_parse(line).ok()?;
        if !entries.is_empty() {
            entries.push(ShellEntry::Operator {
                op: ";".to_owned(),
                pattern: None,
            });
        }
        entries.extend(parsed);
    }
    Some(entries)
}

fn unsupported(summary: &'static str) -> ShellAssessment {
    ShellAssessment {
        risk: ShellRisk::Command,
        summary,
        segments: Vec::new(),
        supported: false,
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
