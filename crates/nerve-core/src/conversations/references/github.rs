//! GitHub issues and pull requests a conversation mentions or creates.

use nerve_compat::text;
use nerve_contracts::{ConversationReference, ConversationReferenceRelationship as Relationship};
use regex::Regex;
use std::collections::{BTreeSet, HashSet};
use std::sync::LazyLock;
use url::Url;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Repository {
    pub host: String,
    pub owner: String,
    pub repo: String,
}

/// The command or script of a tool call that may run `gh pr create` or `gh issue create`.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Source<'a> {
    Shell(&'a str),
    Python(&'a str),
}

macro_rules! pattern {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Regex> =
            LazyLock::new(|| Regex::new($pattern).expect("a valid pattern"));
    };
}

pattern!(REMOTE_PATH, r"^/([^/]+)/([^/]+?)/?$");
pattern!(
    SCP_REMOTE,
    r"^[^@/]+@([^/:]+):([^/]+)/([^/\s]+?)(?:\.git)?/?$"
);
pattern!(FENCE, r"^\s{0,3}(`{3,}|~{3,})");
pattern!(PULL_CUE, r"(?i)(?:(?-u:\b)PR|(?-u:\b)pull request)\s*$");
pattern!(ISSUE_CUE, r"(?i)(?-u:\b)issue\s*$");
pattern!(HEREDOC_DASH, r#"<<(-?)\s*"([A-Za-z_][0-9A-Za-z_.-]*)""#);
pattern!(HEREDOC_SINGLE, r"<<(-?)\s*'([A-Za-z_][0-9A-Za-z_.-]*)'");
pattern!(HEREDOC_BARE, r"<<(-?)\s*([A-Za-z_][0-9A-Za-z_.-]*)");
pattern!(URLS, r#"(?i)https?://[^\s<>"'`]+"#);
pattern!(ALL_URLS, r"(?i)https?://\S+");
pattern!(
    REFERENCE_PATH,
    r"^/([^/]+)/([^/]+)/(pull|issues)/([1-9][0-9]*)(?:/|$)"
);
pattern!(
    SHORTHAND,
    r"([0-9A-Za-z_.-]+)/([0-9A-Za-z_.-]+)#([1-9][0-9]*)(?-u:\b)"
);
pattern!(NUMBER, r"#([1-9][0-9]*)(?-u:\b)");
pattern!(ASSIGNMENT, r"^[A-Za-z_][0-9A-Za-z_]*=");
pattern!(CREATE, r"^create(?:[;&|)}]|$)");
pattern!(
    COMMAND_START,
    r"&&|[;|(\n{]|\$\(|(?-u:\b)(?:do|then|else)(?-u:\b)"
);
pattern!(
    PYTHON_CREATE,
    r#"["']gh\s+(pr|issue)\s+create(?-u:\b)|["']gh["']\s*,\s*["'](pr|issue)["']\s*,\s*["']create["']"#
);
pattern!(ALREADY_EXISTS, r"(?i)already exists:?\s*$");

pub(crate) fn parse_remote(remote: &str) -> Option<Repository> {
    let value = text::trim(remote);
    if value.contains("://") {
        let url = Url::parse(value).ok()?;
        if !matches!(url.scheme(), "https" | "http" | "ssh" | "git") {
            return None;
        }
        let path = REMOTE_PATH.captures(url.path())?;
        let repo = &path[2];
        return Some(Repository {
            host: url.host_str().unwrap_or_default().to_lowercase(),
            owner: path[1].to_owned(),
            repo: repo.strip_suffix(".git").unwrap_or(repo).to_owned(),
        });
    }
    let found = SCP_REMOTE.captures(value)?;
    Some(Repository {
        host: found[1].to_lowercase(),
        owner: found[2].to_owned(),
        repo: found[3].to_owned(),
    })
}

fn reference(repo: &Repository, number: &str, kind: &str, https: bool) -> ConversationReference {
    let Repository { host, owner, repo } = repo;
    let path = if kind == "pull_request" {
        "pull"
    } else {
        "issues"
    };
    ConversationReference {
        provider: "github".into(),
        resource_key: format!("{host}/{owner}/{repo}#{number}").to_lowercase(),
        kind: kind.into(),
        relationship: Relationship::Referenced,
        url: https.then(|| format!("https://{host}/{owner}/{repo}/{path}/{number}")),
        container: format!("{owner}/{repo}"),
        identifier: number.into(),
    }
}

fn without_fences(value: &str) -> String {
    let mut fence: Option<(char, usize)> = None;
    let lines: Vec<&str> = value
        .split('\n')
        .map(|line| {
            let marker = FENCE
                .captures(line)
                .and_then(|found| found.get(1))
                .map(|marker| (marker.as_str().chars().next(), marker.len()));
            if let Some((character, length)) = fence {
                if marker.is_some_and(|(found, size)| found == Some(character) && size >= length) {
                    fence = None;
                }
                return "";
            }
            if let Some((Some(character), length)) = marker {
                fence = Some((character, length));
                return "";
            }
            line
        })
        .collect();
    lines.join("\n")
}

fn cue(before: &str) -> &'static str {
    if PULL_CUE.is_match(before) {
        "pull_request"
    } else if ISSUE_CUE.is_match(before) {
        "issue"
    } else {
        "unknown"
    }
}

/// Heredoc bodies are data, and stray apostrophes in them would break quote masking.
fn without_heredoc_bodies(command: &str) -> String {
    let mut pending: Vec<(String, bool)> = Vec::new();
    let lines: Vec<&str> = command
        .split('\n')
        .map(|line| {
            if let Some((delimiter, tabs)) = pending.first() {
                let body = if *tabs {
                    line.trim_start_matches('\t')
                } else {
                    line
                };
                if body == delimiter {
                    pending.remove(0);
                }
                return "";
            }
            // `<<<` is a here-string, not a heredoc.
            let mut found: Vec<(usize, String, bool)> =
                [&*HEREDOC_DASH, &*HEREDOC_SINGLE, &*HEREDOC_BARE]
                    .iter()
                    .flat_map(|pattern| pattern.captures_iter(line))
                    .filter_map(|captures| {
                        let at = captures.get(0)?.start();
                        (!line[..at].ends_with('<'))
                            .then(|| (at, captures[2].to_owned(), &captures[1] == "-"))
                    })
                    .collect();
            found.sort_by_key(|entry| entry.0);
            pending.extend(found.into_iter().map(|(_, word, tabs)| (word, tabs)));
            line
        })
        .collect();
    lines.join("\n")
}

/// Masks shell quotes in one pass so quoted prose cannot look like a command.
fn mask_quotes(command: &str) -> String {
    let mut masked = String::with_capacity(command.len());
    let mut chars = command.chars();
    while let Some(c) = chars.next() {
        if c != '\'' && c != '"' {
            masked.push(c);
            continue;
        }
        masked.push_str("''");
        while let Some(inner) = chars.next() {
            if inner == c {
                break;
            }
            if c == '"' && inner == '\\' {
                chars.next();
            }
        }
    }
    masked
}

/// Where a URL starts and what it references, for every GitHub URL of a known host.
fn urls(value: &str, remotes: &[Repository]) -> Vec<(usize, ConversationReference)> {
    let mut hosts: HashSet<String> = remotes.iter().map(|r| r.host.to_lowercase()).collect();
    hosts.insert("github.com".into());
    URLS.find_iter(value)
        .filter_map(|found| {
            let trimmed = found
                .as_str()
                .trim_end_matches([')', '.', ',', ';', '!', ']', '}']);
            let url = Url::parse(trimmed).ok()?;
            let path = REFERENCE_PATH.captures(url.path())?;
            let host = url.host_str()?.to_lowercase();
            // The default port parses away, as in the WHATWG standard.
            if !hosts.contains(&host)
                || !url.username().is_empty()
                || url.password().is_some_and(|password| !password.is_empty())
                || url.port().is_some()
            {
                return None;
            }
            let repo = Repository {
                host,
                owner: path[1].to_owned(),
                repo: path[2].to_owned(),
            };
            let kind = if &path[3] == "pull" {
                "pull_request"
            } else {
                "issue"
            };
            let https = url.scheme() == "https";
            Some((found.start(), reference(&repo, &path[4], kind, https)))
        })
        .collect()
}

/// Not preceded by a word character or a slash.
fn starts_word(value: &str, at: usize) -> bool {
    !value[..at]
        .chars()
        .next_back()
        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '/')
}

/// Matches that start a word; a rejected start is retried one character later.
fn words<'a>(pattern: &'a Regex, value: &'a str) -> impl Iterator<Item = regex::Captures<'a>> {
    let mut at = 0;
    std::iter::from_fn(move || {
        while at <= value.len() {
            let captures = pattern.captures_at(value, at)?;
            let found = captures.get(0)?;
            if starts_word(value, found.start()) {
                at = found.end();
                return Some(captures);
            }
            at = found.start() + 1;
            while !value.is_char_boundary(at) {
                at += 1;
            }
        }
        None
    })
}

pub(crate) fn prompt_references(value: &str, remotes: &[Repository]) -> Vec<ConversationReference> {
    let clean = without_fences(value);
    let mut found = urls(&clean, remotes);
    // Without URLs their path segments cannot become shorthand.
    let shorthand =
        ALL_URLS.replace_all(&clean, |url: &regex::Captures<'_>| " ".repeat(url[0].len()));
    for captures in words(&SHORTHAND, &shorthand) {
        let at = captures.get(0).map_or(0, |m| m.start());
        let repo = Repository {
            host: "github.com".into(),
            owner: captures[1].to_owned(),
            repo: captures[2].to_owned(),
        };
        let kind = cue(&shorthand[..at]);
        found.push((at, reference(&repo, &captures[3], kind, true)));
    }
    let keys: BTreeSet<String> = remotes
        .iter()
        .map(|r| format!("{}/{}/{}", r.host, r.owner, r.repo).to_lowercase())
        .collect();
    if keys.len() == 1
        && let Some(repo) = remotes.last()
    {
        for captures in words(&NUMBER, &shorthand) {
            let at = captures.get(0).map_or(0, |m| m.start());
            let kind = cue(&shorthand[..at]);
            if kind != "unknown" {
                found.push((at, reference(repo, &captures[1], kind, true)));
            }
        }
    }
    found.sort_by_key(|entry| entry.0);
    found.into_iter().map(|entry| entry.1).collect()
}

/// The `gh pr|issue create` subcommand of the command starting here, after common wrappers
/// and assignments. A token scan keeps this linear on adversarial input.
fn create_subcommand(command: &str) -> Option<&str> {
    let window: String = command.chars().take(1000).collect();
    let line = window.split('\n').next().unwrap_or_default();
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let mut index = 0;
    while let Some(&token) = tokens.get(index) {
        if token == "timeout" || token == "env" {
            index += 1;
            while tokens.get(index).is_some_and(|next| next.starts_with('-')) {
                index += 1;
            }
            if token == "timeout" {
                index += 1; // The duration.
            }
        } else if matches!(token, "command" | "exec" | "time" | "nohup")
            || ASSIGNMENT.is_match(token)
        {
            index += 1;
        } else {
            break;
        }
    }
    let rest = tokens.get(index..)?;
    let subcommand = match (rest.first(), rest.get(1)) {
        (Some(&"gh"), Some(&"pr")) => "pr",
        (Some(&"gh"), Some(&"issue")) => "issue",
        _ => return None,
    };
    CREATE
        .is_match(rest.get(2).unwrap_or(&""))
        .then_some(subcommand)
}

/// The reference kinds the source actually creates.
fn created_kinds(source: Source<'_>) -> HashSet<&'static str> {
    let kind = |subcommand: &str| {
        if subcommand == "pr" {
            "pull_request"
        } else {
            "issue"
        }
    };
    match source {
        Source::Shell(command) => {
            // A gh command at a command start, not quoted prose, echo or scripts.
            let value = mask_quotes(&without_heredoc_bodies(command));
            std::iter::once(0)
                .chain(COMMAND_START.find_iter(&value).map(|m| m.end()))
                .filter_map(|start| create_subcommand(&value[start..]).map(kind))
                .collect()
        }
        // A heuristic, not a Python parser: a string starting with the command, or argv.
        Source::Python(code) => PYTHON_CREATE
            .captures_iter(code)
            .filter_map(|found| found.get(1).or_else(|| found.get(2)))
            .map(|subcommand| kind(subcommand.as_str()))
            .collect(),
    }
}

pub(crate) fn created_references(
    source: Source<'_>,
    exit_code: Option<i64>,
    output: &str,
    remotes: &[Repository],
) -> Vec<ConversationReference> {
    if exit_code != Some(0) {
        return Vec::new();
    }
    let kinds = created_kinds(source);
    if kinds.is_empty() {
        return Vec::new();
    }
    let mut result: Vec<ConversationReference> = Vec::new();
    for (at, mut found) in urls(output, remotes) {
        // gh reports an existing one as "... already exists:" followed by its URL.
        let start = output[..at]
            .char_indices()
            .rev()
            .nth(199)
            .map_or(0, |(index, _)| index);
        if !kinds.contains(found.kind.as_str())
            || ALREADY_EXISTS.is_match(&output[start..at])
            || result.iter().any(|r| r.resource_key == found.resource_key)
        {
            continue;
        }
        found.relationship = Relationship::Created;
        result.push(found);
    }
    result
}
