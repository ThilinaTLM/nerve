//! MCP servers: the user's `<home>/config/mcp.json` and a project's
//! `<project>/.nerve/config/mcp.json`, in the `mcpServers` shape other MCP clients share.
//! Files are read on every use. An entry runs only after the user approved its exact
//! content. Only Nerve's own files are read, never other clients'.

use nerve_contracts::{
    McpGrantSnapshot, McpGrantSnapshotEnvItem, McpGrantSnapshotHeadersItem, McpReference,
    McpReferenceField as Field, McpReferenceKind as Kind, McpTransport,
};
use regex::{Captures, Regex};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const FILENAME: &str = "mcp.json";

pub fn user_path(home: &Path) -> PathBuf {
    home.join("config").join(FILENAME)
}

pub fn project_path(project_dir: &Path) -> PathBuf {
    project_dir.join(".nerve").join("config").join(FILENAME)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    User,
    Project,
}

impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Project => "project",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub http: bool,
    /// The entry as written; its fields were checked.
    pub config: Map<String, Value>,
}

impl Entry {
    fn text(&self, key: &str) -> Option<&str> {
        self.config.get(key).and_then(Value::as_str)
    }

    fn args(&self) -> impl Iterator<Item = &str> {
        let args = self.config.get("args").and_then(Value::as_array);
        args.into_iter().flatten().filter_map(Value::as_str)
    }

    /// `env` or `headers`, in file order.
    fn pairs(&self, key: &str) -> impl Iterator<Item = (&str, &str)> {
        let map = self.config.get(key).and_then(Value::as_object);
        map.into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.as_str(), v.as_str()?)))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConfigFile {
    pub path: PathBuf,
    pub exists: bool,
    /// Valid entries, in file order.
    pub servers: Vec<Entry>,
    /// Why the file or an entry is invalid; an invalid entry is left out of `servers`.
    pub problems: Vec<String>,
}

/// Fields this host reads; others are refused so a typo does not silently do nothing.
const KNOWN_FIELDS: [&str; 10] = [
    "type",
    "command",
    "args",
    "env",
    "cwd",
    "url",
    "headers",
    "enabled",
    "description",
    "timeout",
];

static SERVER_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_-]+$").expect("pattern"));

fn is_string_record(value: &Value) -> bool {
    value
        .as_object()
        .is_some_and(|map| map.values().all(Value::is_string))
}

/// One entry of the `mcpServers` shape, as pi-mcp checks it: whether it is an HTTP
/// server, or why it is invalid.
fn validate(name: &str, raw: &Value) -> Result<(bool, Map<String, Value>), String> {
    if !SERVER_NAME.is_match(name) {
        return Err(format!(
            r#"invalid server name "{name}" (use letters, digits, "_" and "-")"#
        ));
    }
    let Some(entry) = raw.as_object() else {
        return Err(format!(r#"server "{name}" must be an object"#));
    };
    let fail = |error: &str| Err(format!(r#"server "{name}": {error}"#));
    let get = |key| entry.get(key);
    if get("enabled").is_some_and(|v| !v.is_boolean()) {
        return fail("enabled must be a boolean");
    }
    if get("protocol").is_some_and(|v| v != "auto" && v != "2026-07-28") {
        return fail(r#"protocol must be "auto" or "2026-07-28""#);
    }
    if get("description").is_some_and(|v| !v.is_string()) {
        return fail("description must be a string");
    }
    if get("timeout").is_some_and(|v| v.as_f64().is_none_or(|t| t <= 0.0)) {
        return fail("timeout must be a positive number of seconds");
    }
    let kind = get("type");
    if kind.is_some_and(|k| k == "sse") {
        return fail("legacy SSE transport is not supported; use the streamable HTTP URL");
    }
    let type_is =
        |allowed: &[&str]| kind.is_none_or(|k| k.as_str().is_some_and(|k| allowed.contains(&k)));
    if let Some(url) = get("url").and_then(Value::as_str)
        && type_is(&["http", "streamable-http"])
    {
        let parsed = nerve_net::Url::parse(url);
        if !parsed.is_ok_and(|u| matches!(u.scheme(), "http" | "https")) {
            return fail("url must be an http or https URL");
        }
        if get("headers").is_some_and(|v| !is_string_record(v)) {
            return fail("headers must map names to strings");
        }
        if get("oauth").is_some_and(|v| !v.is_object()) {
            return fail("oauth must be an object");
        }
        return Ok((true, entry.clone()));
    }
    if get("command").is_some_and(Value::is_string) && type_is(&["stdio"]) {
        let strings = |v: &Value| v.as_array().is_some_and(|a| a.iter().all(Value::is_string));
        if get("args").is_some_and(|v| !strings(v)) {
            return fail("args must be an array of strings");
        }
        if get("env").is_some_and(|v| !is_string_record(v)) {
            return fail("env must map names to strings");
        }
        if get("cwd").is_some_and(|v| !v.is_string()) {
            return fail("cwd must be a string");
        }
        return Ok((false, entry.clone()));
    }
    Err(format!(
        r#"server "{name}" needs either "command" (stdio) or "url" (streamable HTTP)"#
    ))
}

/// Parses the text of an `mcp.json`.
pub fn parse(path: &Path, text: &str) -> ConfigFile {
    let mut file = ConfigFile {
        path: path.to_path_buf(),
        exists: true,
        ..ConfigFile::default()
    };
    let raw = match nerve_compat::json::parse(text) {
        Ok(raw) => raw,
        Err(error) => {
            // Only the position: a message can quote the text, which may hold a token.
            let (line, column) = (error.line(), error.column());
            let before: usize = text
                .split_inclusive('\n')
                .take(line.saturating_sub(1))
                .map(nerve_compat::utf16::len)
                .sum();
            let position = before + column.saturating_sub(1);
            file.problems.push(format!(
                "not valid JSON (at position {position} (line {line} column {column}))"
            ));
            return file;
        }
    };
    let Some(raw) = raw.as_object() else {
        file.problems.push("must be a JSON object".to_string());
        return file;
    };
    for key in raw.keys() {
        if key != "mcpServers" && key != "$schema" {
            file.problems
                .push(format!(r#"unknown field "{key}" (expected "mcpServers")"#));
        }
    }
    let entries = match raw.get("mcpServers").filter(|v| !v.is_null()) {
        None => return file,
        Some(Value::Object(entries)) => entries,
        Some(_) => {
            file.problems
                .push("mcpServers must map server names to entries".to_string());
            return file;
        }
    };
    for (name, entry) in entries {
        let (http, config) = match validate(name, entry) {
            Ok(valid) => valid,
            Err(problem) => {
                file.problems.push(problem);
                continue;
            }
        };
        let unknown: Vec<&str> = config
            .keys()
            .map(String::as_str)
            .filter(|key| !KNOWN_FIELDS.contains(key))
            .collect();
        if !unknown.is_empty() {
            let listed: Vec<String> = unknown.iter().map(|k| format!("\"{k}\"")).collect();
            let oauth = if unknown.contains(&"oauth") {
                " (OAuth sign-in is not supported yet; pass a token in headers)"
            } else {
                ""
            };
            file.problems.push(format!(
                r#"server "{name}": {} {} not supported{oauth}"#,
                listed.join(", "),
                if unknown.len() == 1 { "is" } else { "are" }
            ));
            continue;
        }
        file.servers.push(Entry {
            name: name.clone(),
            http,
            config,
        });
    }
    file
}

/// Reads an `mcp.json`; a missing file has no servers and no problems.
pub async fn read(path: &Path) -> ConfigFile {
    match tokio::fs::read(path).await {
        Ok(bytes) => parse(path, &String::from_utf8_lossy(&bytes)),
        Err(error) => ConfigFile {
            path: path.to_path_buf(),
            exists: error.kind() != std::io::ErrorKind::NotFound,
            servers: Vec::new(),
            problems: if error.kind() == std::io::ErrorKind::NotFound {
                Vec::new()
            } else {
                vec![format!("cannot be read ({error})")]
            },
        },
    }
}

static SECRET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\$\{secret:([A-Za-z0-9_-]+)\}").expect("pattern"));
static VARIABLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\$\{([A-Za-z_][A-Za-z0-9_]*)(?::-([^}]*))?\}").expect("pattern"));
/// Either kind, so that expansion makes a single pass.
static REFERENCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\$\{(?:secret:([A-Za-z0-9_-]+)|([A-Za-z_][A-Za-z0-9_]*)(?::-([^}]*))?)\}")
        .expect("pattern")
});

/// Every `${VAR}` and `${secret:name}` the entry references, with where the value goes.
pub fn references(entry: &Entry) -> Vec<McpReference> {
    let mut found: Vec<McpReference> = Vec::new();
    let mut scan = |value: &str, field: Field, key: Option<&str>| {
        for (pattern, kind) in [(&SECRET, Kind::Secret), (&VARIABLE, Kind::Env)] {
            for matched in pattern.captures_iter(value) {
                let reference = McpReference {
                    kind,
                    name: matched[1].to_string(),
                    field,
                    key: key.filter(|k| !k.is_empty()).map(str::to_string),
                };
                if !found.contains(&reference) {
                    found.push(reference);
                }
            }
        }
    };
    if entry.http {
        scan(entry.text("url").unwrap_or_default(), Field::Url, None);
        for (key, value) in entry.pairs("headers") {
            scan(value, Field::Headers, Some(key));
        }
    } else {
        scan(
            entry.text("command").unwrap_or_default(),
            Field::Command,
            None,
        );
        for arg in entry.args() {
            scan(arg, Field::Args, None);
        }
        for (key, value) in entry.pairs("env") {
            scan(value, Field::Env, Some(key));
        }
        if let Some(cwd) = entry.text("cwd") {
            scan(cwd, Field::Cwd, None);
        }
    }
    found
}

/// The names of the secrets an entry references.
pub fn secret_names(entry: &Entry) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for reference in references(entry) {
        if reference.kind == Kind::Secret && !names.contains(&reference.name) {
            names.push(reference.name);
        }
    }
    names
}

/// Variables that change what a program runs or where it looks.
static EXECUTION_VARIABLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(PATH|NODE_OPTIONS|NODE_PATH|NODE_EXTRA_CA_CERTS|NODE_TLS_REJECT_UNAUTHORIZED|LD_.*|DYLD_.*|PYTHON.*|PERL5?LIB|PERL5OPT|RUBY.*|GEM_.*|CLASSPATH|JAVA_TOOL_OPTIONS|_JAVA_OPTIONS|JDK_JAVA_OPTIONS|BASH_ENV|ENV|SHELL|IFS|HOME|USERPROFILE|PATHEXT|COMSPEC|GIT_SSH.*|GIT_EXEC_PATH|GOFLAGS|GOPATH|CARGO_.*|RUSTC.*|PIP_.*|NPM_CONFIG_.*|UV_.*)$").expect("pattern")
});

/// What the user reviews and approves: the command line or URL, the working directory,
/// every environment entry or header as written and where each reference goes.
pub fn grant_snapshot(entry: &Entry) -> McpGrantSnapshot {
    let owned = |value: Option<&str>| value.map(str::to_string);
    let mut grants = McpGrantSnapshot {
        transport: if entry.http {
            McpTransport::Http
        } else {
            McpTransport::Stdio
        },
        command: None,
        args: None,
        url: None,
        cwd: None,
        env: None,
        headers: None,
        inherits_environment: None,
        references: references(entry),
    };
    if entry.http {
        grants.url = owned(entry.text("url"));
        let headers: Vec<_> = entry
            .pairs("headers")
            .map(|(name, value)| McpGrantSnapshotHeadersItem {
                name: name.to_string(),
                value: value.to_string(),
            })
            .collect();
        grants.headers = Some(headers).filter(|h| !h.is_empty());
    } else {
        grants.command = owned(entry.text("command"));
        let args: Vec<String> = entry.args().map(str::to_string).collect();
        grants.args = Some(args).filter(|a| !a.is_empty());
        grants.cwd = owned(entry.text("cwd").filter(|c| !c.is_empty()));
        let env: Vec<_> = entry
            .pairs("env")
            .map(|(name, value)| McpGrantSnapshotEnvItem {
                name: name.to_string(),
                value: value.to_string(),
                changes_execution: EXECUTION_VARIABLE.is_match(name),
            })
            .collect();
        grants.env = Some(env).filter(|e| !e.is_empty());
        grants.inherits_environment = Some(true);
    }
    grants
}

/// What else to weigh in a review, beyond what the grants list shows.
pub fn review_notes(grants: &McpGrantSnapshot) -> Vec<String> {
    let mut notes = Vec::new();
    if grants.inherits_environment == Some(true) {
        notes.push(format!(
            "Starts `{}` with Nerve's whole environment (every variable Nerve was started with), plus the entries listed.",
            grants.command.as_deref().unwrap_or_default()
        ));
    }
    let flagged: Vec<String> = grants
        .env
        .iter()
        .flatten()
        .filter(|variable| variable.changes_execution)
        .map(|variable| format!("`{}`", variable.name))
        .collect();
    if !flagged.is_empty() {
        let s = if flagged.len() == 1 { "s" } else { "" };
        notes.push(format!(
            "{} change{s} what runs or where it looks.",
            flagged.join(", ")
        ));
    }
    notes
}

/// What can leave the machine, never a value.
pub fn sends_sentences(grants: &McpGrantSnapshot) -> Vec<String> {
    let target = grants
        .url
        .as_deref()
        .or(grants.command.as_deref())
        .unwrap_or_default();
    grants
        .references
        .iter()
        .map(|reference| {
            let noun = if reference.kind == Kind::Secret {
                "secret"
            } else {
                "environment variable"
            };
            let what = format!("{noun} `{}`", reference.name);
            let key = reference.key.as_deref().unwrap_or("undefined");
            match reference.field {
                Field::Headers => format!("Sends {what} to `{target}` in header `{key}`."),
                Field::Url => format!("Puts {what} in the URL `{target}`."),
                Field::Env => {
                    format!("Passes {what} to `{target}` in environment variable `{key}`.")
                }
                Field::Args => format!("Passes {what} to `{target}` as an argument."),
                Field::Cwd => format!("Uses {what} in the working directory of `{target}`."),
                Field::Command => format!("Uses {what} in the command `{target}`."),
            }
        })
        .collect()
}

/// The values a resolved entry draws on besides its own text.
#[derive(Clone, Default)]
pub struct Expansion {
    /// The server process's environment.
    pub env: BTreeMap<String, String>,
    /// Secret values by name, from the scope's vault entries; absent: not set.
    pub secrets: BTreeMap<String, String>,
}

/// An environment variable; with `ignore_case` (Windows, which writes `Path`) in any case.
fn variable<'a>(
    env: &'a BTreeMap<String, String>,
    name: &str,
    ignore_case: bool,
) -> Option<&'a String> {
    env.get(name).or_else(|| {
        let mut entries = env.iter();
        ignore_case
            .then(|| entries.find(|(key, _)| key.eq_ignore_ascii_case(name)))
            .flatten()
            .map(|(_, value)| value)
    })
}

/// Shortest value worth hiding: shorter ones would mangle ordinary text.
const MIN_REDACTED_UNITS: usize = 4;

/// Replaces the values an entry expanded, also URL- and JSON-escaped, in text that
/// leaves the host.
#[derive(Clone, Default)]
pub struct Redactor(Vec<(String, String)>);

impl Redactor {
    pub fn new(entry: &Entry, expansion: &Expansion) -> Self {
        let mut replacements: Vec<(String, String)> = Vec::new();
        for reference in references(entry) {
            let (values, noun) = match reference.kind {
                Kind::Secret => (&expansion.secrets, "secret"),
                Kind::Env => (&expansion.env, "env"),
            };
            let found = match reference.kind {
                Kind::Secret => values.get(&reference.name),
                Kind::Env => variable(values, &reference.name, cfg!(windows)),
            };
            let Some(value) = found.filter(|v| nerve_compat::utf16::len(v) >= MIN_REDACTED_UNITS)
            else {
                continue;
            };
            let label = format!("[{noun}:{}]", reference.name);
            let quoted = nerve_compat::json::quote(value);
            let forms = [
                value.clone(),
                nerve_compat::url::encode_uri_component(value),
                quoted[1..quoted.len() - 1].to_string(),
            ];
            for (at, form) in forms.iter().enumerate() {
                if !forms[..at].contains(form) {
                    replacements.push((form.clone(), label.clone()));
                }
            }
        }
        replacements.sort_by_key(|(value, _)| std::cmp::Reverse(nerve_compat::utf16::len(value)));
        Self(replacements)
    }

    pub fn redact(&self, text: &str) -> String {
        self.0
            .iter()
            .fold(text.to_string(), |text, (value, label)| {
                text.replace(value, label)
            })
    }
}

/// `sha256:<hex>` of the entry as written (canonical JSON, nothing expanded) and its
/// scope.
pub fn digest(scope: Scope, entry: &Entry) -> String {
    let value = json!({ "scope": scope.as_str(), "entry": entry.config });
    let hash = Sha256::digest(nerve_compat::json::canonical_by_code_units(&value).as_bytes());
    let hex: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("sha256:{hex}")
}

/// Who reads a message: the agent (tool errors) or the user (Settings).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audience {
    Agent,
    User,
}

/// Variables or secrets an entry references that have no value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unset {
    pub env: Vec<String>,
    pub secrets: Vec<String>,
    /// Where the user sets a missing secret.
    secrets_page: String,
}

impl Unset {
    pub fn describe(&self, audience: Audience) -> String {
        let list = |names: &[String]| {
            let quoted: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
            quoted.join(", ")
        };
        let form = |names: &[String]| {
            if names.len() == 1 {
                ("", "is", "it")
            } else {
                ("s", "are", "them")
            }
        };
        let mut parts = Vec::new();
        if !self.env.is_empty() {
            let (s, is, them) = form(&self.env);
            parts.push(match audience {
                Audience::Agent => format!(
                    "environment variable{s} {} {is} not set in Nerve's environment (referenced in mcp.json)",
                    self.env.join(", ")
                ),
                Audience::User => format!(
                    "Environment variable{s} {} {is} not set in Nerve's environment. Set {them} where Nerve starts, then restart it.",
                    list(&self.env)
                ),
            });
        }
        if !self.secrets.is_empty() {
            let (s, is, them) = form(&self.secrets);
            parts.push(match audience {
                Audience::Agent => format!(
                    "secret{s} {} {is} not set; the user adds {them} in {}",
                    self.secrets.join(", "),
                    self.secrets_page
                ),
                Audience::User => format!(
                    "Secret{s} {} {is} not set. Enter {them} under Environment or Headers on the server's page.",
                    list(&self.secrets)
                ),
            });
        }
        parts.join(if audience == Audience::Agent {
            "; "
        } else {
            " "
        })
    }
}

/// An entry ready to connect: variables expanded, `cwd` absolute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolved {
    Stdio {
        command: String,
        args: Vec<String>,
        env: Vec<(String, String)>,
        cwd: PathBuf,
    },
    Http {
        url: String,
        headers: Vec<(String, String)>,
    },
}

fn expand_home(path: String) -> String {
    match std::env::home_dir() {
        Some(home) if path == "~" => home.to_string_lossy().into_owned(),
        Some(home) if path.starts_with("~/") => {
            home.join(&path[2..]).to_string_lossy().into_owned()
        }
        _ => path,
    }
}

/// Expands every string the entry passes on and resolves a relative `cwd` against the
/// conversation's project directory, also the default. The error names unset values.
pub fn resolve(
    entry: &Entry,
    project_dir: &Path,
    expansion: &Expansion,
    secrets_page: &str,
) -> Result<Resolved, Unset> {
    let mut unset = Unset {
        env: Vec::new(),
        secrets: Vec::new(),
        secrets_page: secrets_page.to_string(),
    };
    let mut expand = |value: &str| {
        // One pass over the original text: an expanded value is never expanded again.
        let expanded = REFERENCE.replace_all(value, |found: &Captures<'_>| {
            let missing = |list: &mut Vec<String>, name: &str| {
                if !list.iter().any(|n| n == name) {
                    list.push(name.to_string());
                }
                String::new()
            };
            if let Some(secret) = found.get(1) {
                let value = expansion.secrets.get(secret.as_str()).cloned();
                return value.unwrap_or_else(|| missing(&mut unset.secrets, secret.as_str()));
            }
            let name = &found[2];
            match variable(&expansion.env, name, cfg!(windows)).filter(|v| !v.is_empty()) {
                Some(value) => value.clone(),
                None => match found.get(3) {
                    Some(fallback) => fallback.as_str().to_string(),
                    None => missing(&mut unset.env, name),
                },
            }
        });
        expanded.into_owned()
    };
    let resolved = if entry.http {
        Resolved::Http {
            url: expand(entry.text("url").unwrap_or_default()),
            headers: entry
                .pairs("headers")
                .map(|(k, v)| (k.to_string(), expand(v)))
                .collect(),
        }
    } else {
        let cwd = match entry.text("cwd").filter(|c| !c.is_empty()) {
            Some(cwd) => expand_home(expand(cwd)),
            None => project_dir.to_string_lossy().into_owned(),
        };
        let command = expand_home(expand(entry.text("command").unwrap_or_default()));
        Resolved::Stdio {
            command,
            args: entry.args().map(&mut expand).collect(),
            env: entry
                .pairs("env")
                .map(|(k, v)| (k.to_string(), expand(v)))
                .collect(),
            cwd: nerve_tools::exec::path::resolve(project_dir, &cwd),
        }
    };
    if unset.env.is_empty() && unset.secrets.is_empty() {
        Ok(resolved)
    } else {
        Err(unset)
    }
}

#[cfg(test)]
#[path = "tests/config.rs"]
mod tests;
