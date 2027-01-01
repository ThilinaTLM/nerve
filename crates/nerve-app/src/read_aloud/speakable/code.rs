//! How inline code is spoken (the web's `speakable-code.ts`): identifiers and
//! file names as words, commands and other code pointed at ("the command
//! shown", "the code shown").

use std::sync::LazyLock;

use fancy_regex::Regex;

use super::prose::{replace, rule};
use crate::files::paths::is_windows_drive_root;

/// A single code token longer than this is "the code shown".
const INLINE_CODE_MAX_CHARS: usize = 40;
/// Quoted output read as words is at most this many words.
const PROSE_MAX_WORDS: usize = 8;

/// `a.b.c`, optionally called with plain arguments:
/// `track_gauge_mm(standard=True)`.
static IDENTIFIER_CALL: LazyLock<Regex> = LazyLock::new(|| {
    rule(
        r#"^([A-Za-z_$][A-Za-z0-9_$-]*(?:\.[A-Za-z_$][A-Za-z0-9_$-]*)*)(?:\([A-Za-z0-9_$.,'"=:-]*\))?$"#,
    )
});
static CLI_FLAG: LazyLock<Regex> = LazyLock::new(|| rule(r"^--?[A-Za-z][A-Za-z0-9_-]*$"));
static NUMBER: LazyLock<Regex> = LazyLock::new(|| rule(r"^[0-9]+(?:\.[0-9]+)*$"));
/// A plain word, optionally ending in light punctuation: "ok,", "Failed:".
static PROSE_WORD: LazyLock<Regex> = LazyLock::new(|| rule(r"^[A-Za-z][a-z']*[,.:;!?]?$"));

/// Programs whose name starts a command line (`ls -la`, `git status`).
const CLI_PROGRAMS: [&str; 38] = [
    "ls", "cd", "git", "npm", "pnpm", "npx", "yarn", "node", "python", "python3", "pip", "cargo",
    "rustc", "go", "docker", "kubectl", "curl", "wget", "make", "sudo", "rm", "mv", "cp", "cat",
    "grep", "rg", "find", "echo", "export", "chmod", "ssh", "brew", "apt", "tsc", "deno", "bun",
    "uv", "gh",
];

/// How one inline code span is spoken: as words (identifiers, file names,
/// numbers), or pointed at as "the command shown" / "the code shown".
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CodeReading {
    Words(String),
    Command,
    Code,
}

fn matches(rule: &Regex, text: &str) -> bool {
    rule.is_match(text).unwrap_or(false)
}

pub fn classify_code(code: &str) -> CodeReading {
    let value = code.trim();
    if value.is_empty() {
        return CodeReading::Words(String::new());
    }
    if matches!(value, "\"\"" | "''" | "``") {
        return CodeReading::Words("an empty string".into());
    }
    let tokens: Vec<&str> = value.split_whitespace().collect();
    let command = is_command(value, &tokens);
    if let Some(words) = prose_words(&tokens)
        && !command
    {
        return CodeReading::Words(words);
    }
    if tokens.len() > 1 {
        return if command {
            CodeReading::Command
        } else {
            CodeReading::Code
        };
    }
    if is_path(value) {
        let name = file_name(value);
        // A directory (trailing slash) is named as a folder.
        return CodeReading::Words(if value.ends_with(['/', '\\']) {
            format!("{name} folder")
        } else {
            name
        });
    }
    if value.chars().count() > INLINE_CODE_MAX_CHARS {
        return CodeReading::Code;
    }
    if matches(&NUMBER, value) {
        return CodeReading::Words(value.to_string());
    }
    // A flag on its own (`--slot`) is read as its name.
    if matches(&CLI_FLAG, value) {
        return CodeReading::Words(identifier_words(value.trim_start_matches('-')));
    }
    match IDENTIFIER_CALL.captures(value) {
        Ok(Some(call)) => CodeReading::Words(dotted_words(&call[1])),
        _ => CodeReading::Code,
    }
}

/// The words of `a.b.c`, joined with "dot".
fn dotted_words(name: &str) -> String {
    name.split('.')
        .filter(|part| !part.is_empty())
        .map(identifier_words)
        .collect::<Vec<_>>()
        .join(" dot ")
}

fn is_command(value: &str, tokens: &[&str]) -> bool {
    tokens.len() > 1
        && (value.starts_with("$ ")
            || CLI_PROGRAMS.contains(&tokens[0])
            || tokens.iter().any(|token| matches(&CLI_FLAG, token)))
}

/// Quoted output or messages (`ok, no output`, `Failed:`, `return …`) read as
/// the words they are, without their trailing punctuation. `None` when the
/// span is code, or a single bare word (identifiers are split instead).
fn prose_words(tokens: &[&str]) -> Option<String> {
    // An ellipsis stands for "the rest".
    let words: Vec<&str> = tokens
        .iter()
        .copied()
        .filter(|t| !matches!(*t, "…" | "..."))
        .collect();
    if words.is_empty() || words.len() > PROSE_MAX_WORDS {
        return None;
    }
    if !words.iter().all(|word| matches(&PROSE_WORD, word)) {
        return None;
    }
    if let [only] = tokens
        && only.ends_with(|c: char| c.is_ascii_alphabetic() || c == '\'')
    {
        return None;
    }
    let text = words.join(" ");
    Some(
        text.trim_end_matches([',', '.', ':', ';', '!', '?'])
            .to_string(),
    )
}

fn is_path(token: &str) -> bool {
    if !token.contains(['/', '\\']) {
        return false;
    }
    let rest = match token.strip_prefix('~') {
        Some(rest) if rest.starts_with(['/', '\\']) => rest,
        _ if is_windows_drive_root(token) => &token[2..],
        _ => token,
    };
    let mut segments = rest.split(['/', '\\']).filter(|s| !s.is_empty()).peekable();
    segments.peek().is_some()
        && segments.all(|s| {
            s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.@+-".contains(&b))
        })
}

/// `packages/contracts/src/settings.ts` → "settings dot ts".
fn file_name(path: &str) -> String {
    let name = path
        .split(['/', '\\'])
        .rfind(|s| !s.is_empty())
        .unwrap_or_default();
    dotted_words(name)
}

static PLURAL_ACRONYM: LazyLock<Regex> = LazyLock::new(|| rule(r"([A-Z]{2,})s(?![a-z])"));
static HUMP: LazyLock<Regex> = LazyLock::new(|| rule(r"([a-z0-9])([A-Z])"));
static ACRONYM_THEN_WORD: LazyLock<Regex> = LazyLock::new(|| rule(r"([A-Z]+)([A-Z][a-z])"));
/// Stands for the s of a plural acronym while words are split.
const PLURAL: char = '\u{E000}';

/// Splits an identifier into spoken words: `transcriptMenuModel` →
/// "transcript menu model", `snake_case` → "snake case", `getURL` → "get
/// URL". Short all-capital parts stay acronyms (the pronunciation step knows
/// many and spells the rest); a plural one is spelled ("I Ds"); long ones
/// read as words.
pub fn identifier_words(identifier: &str) -> String {
    let acronym =
        |word: &str| (2..=4).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_uppercase());
    let mut out: Vec<String> = Vec::new();
    for part in identifier
        .replace('$', "")
        .split(|c: char| c == '_' || c == '-' || c.is_whitespace())
    {
        // A plural acronym stays one word: userIDs → user IDs.
        let part = replace(part, &PLURAL_ACRONYM, "${1}\u{E000}");
        // getURL → get URL; URLParser → URL Parser; v2Api → v2 Api
        let part = replace(&part, &HUMP, "${1} ${2}");
        let part = replace(&part, &ACRONYM_THEN_WORD, "${1} ${2}");
        for word in part.split(' ').filter(|w| !w.is_empty()) {
            out.push(match word.strip_suffix(PLURAL) {
                Some(letters) if acronym(letters) => spell_plural(letters),
                _ if acronym(word) => word.to_string(),
                _ => word.replace(PLURAL, "s").to_lowercase(),
            });
        }
    }
    out.join(" ")
}

/// "ID" → "I Ds": the plural's s stays on the last letter.
fn spell_plural(letters: &str) -> String {
    let spelled: Vec<String> = letters.chars().map(String::from).collect();
    format!("{}s", spelled.join(" "))
}
