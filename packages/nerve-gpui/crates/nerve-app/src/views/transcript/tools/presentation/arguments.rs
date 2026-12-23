//! What a tool's arguments show before and beside its result: the header
//! argument, argument chips and the persistent argument body (command,
//! diffs, written content). Ported from `tools/lifecycle/core-specs.ts`,
//! `orchestration-specs.ts` and `extension-spec.ts`.

use super::args::{ArgSource, DEFAULT_ENTRY_LIMIT, StructuredEntry};
use super::chips::{Chip, PrimaryArg, Tone, plural_s};
use super::paths::{basename, relative_path_for_display, resolve_display_path};
use super::result::{COLLAPSED_LINES, SLIDE_OVERSCAN_LINES};
use super::view::OpStatus;

const BODY_CHARS: usize = 6_000;
const DRAFT_BODY_CHARS: usize = 24_000;
const TEXT_ARG_CHARS: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Drafting,
    Approval,
    Executing,
    Failed,
    Completed,
}

/// How the persistent argument section behaves across the lifecycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgRegion {
    /// Mounted in every state, including completed.
    Persistent,
    /// Until the result shows output.
    UntilResult,
    /// Until the call settles.
    UntilSettled,
    None,
}

/// The skeleton shown in the result slot while a call executes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkeletonVariant {
    Text,
    List,
    Image,
    Links,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placeholder {
    pub variant: SkeletonVariant,
    pub rows: usize,
}

/// The lifecycle facts of a tool name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spec {
    pub region: ArgRegion,
    pub placeholder: Option<Placeholder>,
    /// Text of the empty result (`No output`).
    pub empty_result: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    Core,
    /// A tool whose result lists extension sections.
    Extension,
    Unknown,
}

const CORE_TOOLS: &[&str] = &[
    "read",
    "bash",
    "python_exec",
    "edit",
    "write",
    "grep",
    "find",
    "ls",
    "ask_user",
    "web_fetch",
    "quick_script",
    "subagent_prompt",
    "subagent_status",
    "subagent_stop",
    "async_bash",
    "plan_present",
];

pub fn is_core_tool(name: &str) -> bool {
    CORE_TOOLS.contains(&name)
}

pub fn spec(name: &str, kind: ToolKind) -> Spec {
    let text = |rows| {
        Some(Placeholder {
            variant: SkeletonVariant::Text,
            rows,
        })
    };
    let s = |region, placeholder, empty_result| Spec {
        region,
        placeholder,
        empty_result,
    };
    match (kind, name) {
        (ToolKind::Extension, _) => s(ArgRegion::None, text(3), Some("No output")),
        (_, "read") => s(ArgRegion::None, None, None),
        (_, "bash" | "python_exec" | "quick_script") => {
            s(ArgRegion::Persistent, text(2), Some("No output"))
        }
        (_, "edit" | "write") => s(ArgRegion::Persistent, None, None),
        (_, "grep") => s(ArgRegion::None, None, Some("No matches")),
        (_, "find") => s(ArgRegion::None, None, Some("No files found")),
        (_, "ls") => s(ArgRegion::None, None, Some("Empty directory")),
        (_, "ask_user") => s(ArgRegion::None, None, None),
        (_, "web_fetch") => s(ArgRegion::None, text(3), None),
        (_, "subagent_prompt" | "subagent_stop") => s(ArgRegion::Persistent, None, None),
        (_, "subagent_status" | "async_bash") => s(ArgRegion::None, None, None),
        (_, "plan_present") => s(ArgRegion::UntilResult, None, None),
        _ => s(ArgRegion::UntilResult, None, Some("No output")),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Bash,
    Python,
    Typescript,
    Text,
    Json,
}

impl Language {
    /// The name `markdown::highlight` takes, if it highlights the language.
    pub fn highlight_name(self) -> Option<&'static str> {
        match self {
            Self::Bash => Some("bash"),
            Self::Python => Some("python"),
            Self::Typescript => Some("typescript"),
            Self::Json => Some("json"),
            Self::Text => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyValue {
    pub label: String,
    pub value: String,
    pub mono: bool,
    pub warning: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DiffSection {
    /// The edit's index in the arguments, stable while it streams.
    pub index: usize,
    /// `Edit 2` when the call has several edits.
    pub caption: Option<String>,
    /// `None` while the edit has not started streaming (a skeleton shows).
    pub text: Option<String>,
    pub status: Option<OpStatus>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum ArgBody {
    #[default]
    None,
    Code {
        text: String,
        language: Language,
        label: Option<&'static str>,
        /// Show the last lines (streamed content), not the first.
        tail: bool,
    },
    DiffSections {
        sections: Vec<DiffSection>,
        tail: bool,
    },
    KeyValues(Vec<KeyValue>),
}

impl ArgBody {
    pub fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArgPresentation {
    pub primary: Option<PrimaryArg>,
    pub secondary: Vec<Chip>,
    pub body: ArgBody,
    pub safety_notes: Vec<String>,
}

// --- helpers ----------------------------------------------------------------

/// The last lines of a text; a draft keeps a longer window than a settled one.
pub fn bounded_text(text: &str, draft: bool) -> Option<String> {
    if text.is_empty() {
        return None;
    }
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let limit = if draft { DRAFT_BODY_CHARS } else { BODY_CHARS };
    let count = normalized.chars().count();
    let suffix: String = if count > limit {
        normalized.chars().skip(count - limit).collect()
    } else {
        normalized
    };
    let max_lines = COLLAPSED_LINES + if draft { SLIDE_OVERSCAN_LINES } else { 0 };
    let lines: Vec<&str> = suffix.split('\n').collect();
    let from = lines.len().saturating_sub(max_lines);
    Some(lines[from..].join("\n"))
}

/// The leading lines: a diagram's first line names its type.
fn bounded_head(text: &str) -> Option<String> {
    if text.is_empty() {
        return None;
    }
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let head = normalized
        .split('\n')
        .take(COLLAPSED_LINES)
        .collect::<Vec<_>>()
        .join("\n");
    Some(head.chars().take(BODY_CHARS).collect())
}

fn path_arg(
    source: &ArgSource,
    cwd: &str,
    key: &str,
    fallback: Option<&str>,
) -> Option<PrimaryArg> {
    let path = source
        .string(key)
        .or_else(|| fallback.map(str::to_string))?;
    if path.is_empty() {
        return None;
    }
    let text = if cwd.is_empty() {
        None
    } else {
        relative_path_for_display(&path, cwd)
    }
    .filter(|t| !t.is_empty())
    .unwrap_or_else(|| path.clone());
    let open_path = if path == "." {
        None
    } else if cwd.is_empty() {
        Some(path.clone())
    } else {
        resolve_display_path(&path, cwd)
    };
    Some(PrimaryArg {
        text,
        open_path,
        href: None,
    })
}

fn clip(value: &str) -> String {
    if value.chars().count() > TEXT_ARG_CHARS {
        let head: String = value.chars().take(TEXT_ARG_CHARS - 1).collect();
        format!("{head}…")
    } else {
        value.to_string()
    }
}

fn text_arg(text: Option<&str>, fallback: Option<&str>) -> Option<PrimaryArg> {
    let value = text
        .filter(|t| !t.is_empty())
        .or(fallback.filter(|t| !t.is_empty()))?;
    Some(PrimaryArg::text(clip(value)))
}

fn url_arg(url: Option<&str>) -> Option<PrimaryArg> {
    let url = url.filter(|u| !u.is_empty())?;
    Some(PrimaryArg {
        text: clip(url),
        open_path: None,
        href: Some(url.to_string()),
    })
}

fn code_body(
    text: Option<&str>,
    language: Language,
    force: bool,
    label: &'static str,
    draft: bool,
) -> ArgBody {
    let Some(bounded) = text.and_then(|t| bounded_text(t, draft)) else {
        return ArgBody::None;
    };
    if !force && !bounded.contains('\n') {
        return ArgBody::None;
    }
    ArgBody::Code {
        text: bounded,
        language,
        label: Some(label),
        tail: true,
    }
}

fn key_values(items: Vec<(&str, Option<String>, bool)>) -> ArgBody {
    let visible: Vec<KeyValue> = items
        .into_iter()
        .filter_map(|(label, value, mono)| {
            let value = value.filter(|v| !v.is_empty())?;
            Some(KeyValue {
                label: label.to_string(),
                value,
                mono,
                warning: false,
            })
        })
        .collect();
    if visible.is_empty() {
        ArgBody::None
    } else {
        ArgBody::KeyValues(visible)
    }
}

fn num(n: Option<f64>) -> Option<String> {
    n.map(super::args::js_number)
}

/// An edit's diff: `-old` then `+new` lines, bounded to the tail.
fn edit_diff(source: &ArgSource, draft: bool) -> Option<String> {
    let mut tail: Option<String> = None;
    for (value, marker) in [
        (source.string("oldText"), '-'),
        (source.string("newText"), '+'),
    ] {
        let Some(value) = value.filter(|v| !v.is_empty()) else {
            continue;
        };
        let bounded = bounded_text(&value, draft).unwrap_or_default();
        let part = bounded
            .split('\n')
            .map(|line| format!("{marker}{line}"))
            .collect::<Vec<_>>()
            .join("\n");
        let combined = match &tail {
            Some(existing) => format!("{existing}\n{part}"),
            None => part,
        };
        tail = bounded_text(&combined, draft);
    }
    tail
}

/// `(operations, additions, deletions)` counted from the edits' line counts.
pub fn edit_stats(source: &ArgSource) -> (usize, usize, usize) {
    let edits = source.object_array_sources("edits", usize::MAX);
    let mut additions = 0;
    let mut deletions = 0;
    for edit in &edits {
        additions += edit.string_metrics("newText").map_or(0, |m| m.lines);
        deletions += edit.string_metrics("oldText").map_or(0, |m| m.lines);
    }
    (edits.len(), additions, deletions)
}

/// An argument chip: `key` is `arg:` plus the text with numbers masked unless
/// given, so a chip keeps its identity while its count changes.
pub(super) fn arg_chip(chip: Chip) -> Chip {
    if chip.key.is_empty() {
        let key = format!("arg:{}", super::chips::mask_numbers(&chip.text));
        Chip { key, ..chip }
    } else {
        chip
    }
}

// --- per tool ---------------------------------------------------------------

fn read(source: &ArgSource, stage: Stage, cwd: &str) -> ArgPresentation {
    let offset = source.number("offset");
    let limit = source.number("limit");
    let byte_offset = source.number("byteOffset");
    let byte_limit = source.number("byteLimit");
    let mut secondary = Vec::new();
    if byte_offset.is_some() || byte_limit.is_some() {
        let limit_text = byte_limit
            .map(|l| format!(" +{}", super::args::js_number(l)))
            .unwrap_or_default();
        secondary.push(Chip::new(format!(
            "bytes {}{limit_text}",
            super::args::js_number(byte_offset.unwrap_or(0.))
        )));
    } else if offset.is_some() || limit.is_some() {
        let start = offset.unwrap_or(1.);
        let end = limit
            .map(|l| format!("–{}", super::args::js_number(start + l - 1.)))
            .unwrap_or_default();
        secondary.push(Chip::keyed(
            "read-range",
            format!("lines {}{end}", super::args::js_number(start)),
        ));
    }
    ArgPresentation {
        primary: path_arg(source, cwd, "path", None),
        secondary: secondary.into_iter().map(arg_chip).collect(),
        body: if stage == Stage::Approval {
            key_values(vec![
                ("Path", source.string("path"), true),
                ("Line start", num(offset), false),
                ("Line limit", num(limit), false),
                ("Byte offset", num(byte_offset), false),
                ("Byte limit", num(byte_limit), false),
            ])
        } else {
            ArgBody::None
        },
        safety_notes: Vec::new(),
    }
}

fn bash(source: &ArgSource, stage: Stage) -> ArgPresentation {
    let command = source.string("command");
    let lines = source.string_metrics("command").map_or(0, |m| m.lines);
    let mut secondary = Vec::new();
    if let Some(cwd) = source.string("cwd").filter(|c| !c.is_empty()) {
        secondary.push(Chip::keyed("cwd", format!("cwd {cwd}")).mono());
    }
    if let Some(timeout) = source.number("timeout") {
        secondary.push(Chip::keyed(
            "timeout",
            format!("timeout {}s", super::args::js_number(timeout)),
        ));
    }
    let long = command.as_deref().is_some_and(|c| c.chars().count() > 500) || lines > 1;
    ArgPresentation {
        primary: text_arg(
            if lines <= 1 { command.as_deref() } else { None },
            Some(if command.is_some() {
                "inline command"
            } else {
                "Command"
            }),
        ),
        secondary: secondary.into_iter().map(arg_chip).collect(),
        body: code_body(
            command.as_deref(),
            Language::Bash,
            long,
            "Command",
            stage == Stage::Drafting,
        ),
        safety_notes: vec![
            "Runs a Bash-compatible command in the selected working directory.".into(),
        ],
    }
}

fn python(source: &ArgSource, stage: Stage, cwd: &str) -> ArgPresentation {
    let script = source.string("path");
    let code = source.string("code");
    let lines = source.string_metrics("code").map_or(0, |m| m.lines);
    let env_keys = source.object_keys("env");
    let mut secondary = Vec::new();
    if let Some(run_cwd) = source.string("cwd").filter(|c| !c.is_empty()) {
        secondary.push(Chip::keyed("cwd", format!("cwd {run_cwd}")).mono());
    }
    if let Some(timeout) = source.number("timeout") {
        secondary.push(Chip::keyed(
            "timeout",
            format!("timeout {}s", super::args::js_number(timeout)),
        ));
    }
    if !env_keys.is_empty() {
        secondary.push(Chip::new(plural_s(env_keys.len(), "env key")));
    }
    let allow_write = source
        .boolean("allowFileWrite")
        .or_else(|| source.boolean("allow_file_write"));
    if allow_write == Some(false) {
        secondary.push(Chip::new("writes off").tone(Tone::Warning));
    }
    let long = code.as_deref().is_some_and(|c| c.chars().count() > 500) || lines > 1;
    let mut notes = vec![if allow_write == Some(false) {
        "File writes are disabled.".to_string()
    } else {
        "Python may write files unless the execution policy disables it.".to_string()
    }];
    if !env_keys.is_empty() {
        notes.push(format!(
            "Environment values are hidden; keys: {}.",
            env_keys.join(", ")
        ));
    }
    ArgPresentation {
        primary: if script.is_some() {
            path_arg(source, cwd, "path", None)
        } else {
            text_arg(
                if lines <= 1 { code.as_deref() } else { None },
                Some(if code.is_some() {
                    "inline Python"
                } else {
                    "Python"
                }),
            )
        },
        secondary: secondary.into_iter().map(arg_chip).collect(),
        body: code_body(
            code.as_deref(),
            Language::Python,
            long,
            "Script",
            stage == Stage::Drafting,
        ),
        safety_notes: notes,
    }
}

fn write(source: &ArgSource, stage: Stage, cwd: &str) -> ArgPresentation {
    let content = source.string("content");
    let lines = source.string_metrics("content").map(|m| m.lines);
    ArgPresentation {
        primary: path_arg(source, cwd, "path", None),
        secondary: lines
            .map(|l| vec![arg_chip(Chip::keyed("write-lines", plural_s(l, "line")))])
            .unwrap_or_default(),
        body: match content
            .as_deref()
            .and_then(|c| bounded_text(c, stage == Stage::Drafting))
        {
            Some(text) => ArgBody::Code {
                text,
                language: Language::Text,
                label: None,
                tail: true,
            },
            None => ArgBody::None,
        },
        safety_notes: vec!["Creates the file or overwrites it if it already exists.".into()],
    }
}

fn edit(source: &ArgSource, stage: Stage, cwd: &str) -> ArgPresentation {
    let (operations, additions, deletions) = edit_stats(source);
    let edits = source.object_array_sources("edits", usize::MAX);
    let mut secondary = Vec::new();
    if operations > 0 {
        secondary.push(Chip::keyed("add", format!("+{additions}")).tone(Tone::Success));
        secondary.push(Chip::keyed("del", format!("−{deletions}")).tone(Tone::Destructive));
    }
    let dry_run = source.boolean("dryRun") == Some(true);
    if dry_run {
        secondary.push(Chip::new("dry run").tone(Tone::Info));
    }
    let draft = stage == Stage::Drafting;
    ArgPresentation {
        primary: path_arg(source, cwd, "path", None),
        secondary: secondary.into_iter().map(arg_chip).collect(),
        body: if edits.is_empty() {
            ArgBody::None
        } else {
            ArgBody::DiffSections {
                tail: true,
                sections: edits
                    .iter()
                    .enumerate()
                    .map(|(index, e)| DiffSection {
                        index,
                        caption: (edits.len() > 1).then(|| format!("Edit {}", index + 1)),
                        text: edit_diff(e, draft),
                        status: None,
                    })
                    .collect(),
            }
        },
        safety_notes: vec![if dry_run {
            "Previews the edit without changing the file.".into()
        } else {
            "Applies the proposed changes to the existing file.".into()
        }],
    }
}

fn quick_script(source: &ArgSource, stage: Stage) -> ArgPresentation {
    let code = source.string("code");
    let lines = source.string_metrics("code").map_or(0, |m| m.lines);
    let long = code.as_deref().is_some_and(|c| c.chars().count() > 500) || lines > 1;
    ArgPresentation {
        primary: text_arg(
            if lines <= 1 { code.as_deref() } else { None },
            Some(if code.is_some() { "inline script" } else { "Quick script" }),
        ),
        secondary: source
            .number("timeout")
            .map(|t| {
                vec![arg_chip(Chip::keyed(
                    "timeout",
                    format!("timeout {}s", super::args::js_number(t)),
                ))]
            })
            .unwrap_or_default(),
        body: code_body(code.as_deref(), Language::Typescript, long, "Script", stage == Stage::Drafting),
        safety_notes: vec![
            "Runs a sandboxed script that calls the enabled extensions' SDKs; each SDK call is checked against the permission policy.".into(),
        ],
    }
}

fn grep(source: &ArgSource, stage: Stage) -> ArgPresentation {
    let paths = source.strings("paths");
    let scope = match &paths {
        Some(p) if !p.is_empty() => Some(p.join(", ")),
        _ => source.string("path"),
    };
    let mut secondary = Vec::new();
    if let Some(glob) = source.string("glob").filter(|g| !g.is_empty()) {
        secondary.push(Chip::keyed("glob", format!("glob {glob}")));
    }
    if source.boolean("ignoreCase") == Some(true) {
        secondary.push(Chip::new("ignore case"));
    }
    if let Some(context) = source.number("context").filter(|c| *c > 0.) {
        secondary.push(Chip::new(format!(
            "context {}",
            super::args::js_number(context)
        )));
    }
    if let Some(limit) = source.number("limit").filter(|l| *l != 100.) {
        secondary.push(Chip::new(format!("max {}", super::args::js_number(limit))));
    }
    ArgPresentation {
        primary: text_arg(source.string("pattern").as_deref(), Some("Pattern")),
        secondary: secondary.into_iter().map(arg_chip).collect(),
        body: if stage == Stage::Approval {
            key_values(vec![
                (
                    "Scope",
                    Some(scope.unwrap_or_else(|| "project root".into())),
                    true,
                ),
                (
                    "Pattern mode",
                    Some(
                        if source.boolean("literal") == Some(true) {
                            "literal"
                        } else {
                            "regular expression"
                        }
                        .into(),
                    ),
                    false,
                ),
            ])
        } else {
            ArgBody::None
        },
        safety_notes: Vec::new(),
    }
}

fn find(source: &ArgSource, stage: Stage, cwd: &str) -> ArgPresentation {
    let mut secondary = Vec::new();
    if let Some(path) = source.string("path").filter(|p| !p.is_empty()) {
        let text = if cwd.is_empty() {
            None
        } else {
            relative_path_for_display(&path, cwd)
        }
        .filter(|t| !t.is_empty())
        .unwrap_or(path);
        secondary.push(Chip::new(text).mono());
    }
    if let Some(limit) = source.number("limit").filter(|l| *l != 1000.) {
        secondary.push(Chip::new(format!("max {}", super::args::js_number(limit))));
    }
    ArgPresentation {
        primary: text_arg(source.string("pattern").as_deref(), Some("Glob pattern")),
        secondary: secondary.into_iter().map(arg_chip).collect(),
        body: if stage == Stage::Approval {
            key_values(vec![(
                "Search root",
                Some(
                    source
                        .string("path")
                        .unwrap_or_else(|| "project root".into()),
                ),
                true,
            )])
        } else {
            ArgBody::None
        },
        safety_notes: Vec::new(),
    }
}

fn ls(source: &ArgSource, stage: Stage, cwd: &str) -> ArgPresentation {
    ArgPresentation {
        primary: path_arg(source, cwd, "path", Some(".")),
        secondary: source
            .number("limit")
            .filter(|l| *l != 500.)
            .map(|l| {
                vec![arg_chip(Chip::new(format!(
                    "max {}",
                    super::args::js_number(l)
                )))]
            })
            .unwrap_or_default(),
        body: if stage == Stage::Approval {
            key_values(vec![(
                "Directory",
                Some(
                    source
                        .string("path")
                        .unwrap_or_else(|| "project root".into()),
                ),
                true,
            )])
        } else {
            ArgBody::None
        },
        safety_notes: Vec::new(),
    }
}

fn web_fetch(source: &ArgSource, stage: Stage) -> ArgPresentation {
    let raw = source.boolean("raw") == Some(true);
    ArgPresentation {
        primary: url_arg(source.string("url").as_deref()).or_else(|| text_arg(Some("URL"), None)),
        secondary: vec![arg_chip(Chip::new(if raw {
            "raw download"
        } else {
            "converted"
        }))],
        body: if stage == Stage::Approval {
            key_values(vec![
                ("Destination", source.string("url"), false),
                (
                    "Mode",
                    Some(
                        if raw {
                            "save raw response"
                        } else {
                            "convert to readable text"
                        }
                        .into(),
                    ),
                    false,
                ),
            ])
        } else {
            ArgBody::None
        },
        safety_notes: vec!["Fetches content from an external URL.".into()],
    }
}

fn ask_user(source: &ArgSource) -> ArgPresentation {
    let mut count = source.object_array_sources("questions", 5).len();
    if count == 0 && source.string("question").is_some() {
        count = 1;
    }
    ArgPresentation {
        primary: (count > 0)
            .then(|| text_arg(Some(&plural_s(count, "question")), None))
            .flatten(),
        ..ArgPresentation::default()
    }
}

fn orchestration(name: &str, source: &ArgSource) -> ArgPresentation {
    let primary = match name {
        "subagent_prompt" => {
            let n = source.object_array_sources("assignments", usize::MAX).len();
            (n > 0).then(|| plural_s(n, "sub-agent"))
        }
        "subagent_status" => source.string("name"),
        "subagent_stop" => {
            let n = source.strings("names").map_or(0, |n| n.len());
            (n > 0).then(|| plural_s(n, "sub-agent"))
        }
        "async_bash" => {
            let joined = [source.string("action"), source.string("id")]
                .into_iter()
                .flatten()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            (!joined.is_empty()).then_some(joined)
        }
        _ => None,
    };
    ArgPresentation {
        primary: text_arg(primary.as_deref(), None),
        ..ArgPresentation::default()
    }
}

fn plan_present(source: &ArgSource) -> ArgPresentation {
    match source.string("file_path").filter(|p| !p.is_empty()) {
        Some(path) => ArgPresentation {
            primary: Some(PrimaryArg {
                text: basename(&path).to_string(),
                open_path: Some(path.clone()),
                href: None,
            }),
            secondary: vec![arg_chip(Chip::new(path.clone()).mono().open(path))],
            ..ArgPresentation::default()
        },
        None => ArgPresentation {
            primary: text_arg(Some("Plan review"), None),
            ..ArgPresentation::default()
        },
    }
}

fn entries_body(entries: &[StructuredEntry]) -> ArgBody {
    if entries.is_empty() {
        return ArgBody::None;
    }
    ArgBody::KeyValues(
        entries
            .iter()
            .map(|e| KeyValue {
                label: e.key.clone(),
                value: e.value.clone(),
                mono: true,
                warning: e.redacted,
            })
            .collect(),
    )
}

/// A tool nobody in the catalog knows: its arguments as key/values.
fn unknown(source: &ArgSource, stage: Stage) -> ArgPresentation {
    let entries = source.structured_entries(DEFAULT_ENTRY_LIMIT);
    let primary = entries
        .iter()
        .find(|e| !e.redacted && e.value != "[unavailable]")
        .map(|e| PrimaryArg::text(e.value.clone()));
    // Extension tools are unknown to the client; flagging them as recorded
    // while they run would be wrong, so the chip waits for the result.
    let settled = matches!(stage, Stage::Completed | Stage::Failed);
    ArgPresentation {
        primary,
        secondary: if settled {
            vec![arg_chip(Chip::new("recorded tool").tone(Tone::Warning))]
        } else {
            Vec::new()
        },
        body: entries_body(&entries),
        safety_notes: vec![
            "This tool is not in the active catalog. Review Details before approving it.".into(),
        ],
    }
}

/// An extension's direct tool: the first argument as header and the next
/// three as facts; approval lists every argument.
fn extension(source: &ArgSource, stage: Stage) -> ArgPresentation {
    let entries: Vec<StructuredEntry> = source
        .structured_entries(DEFAULT_ENTRY_LIMIT)
        .into_iter()
        .filter(|e| !e.redacted && e.value != "[unavailable]")
        .collect();
    ArgPresentation {
        primary: entries.first().map(|e| PrimaryArg::text(e.value.clone())),
        secondary: entries
            .iter()
            .skip(1)
            .take(3)
            .map(|e| arg_chip(Chip::new(format!("{} {}", e.key, e.value))))
            .collect(),
        body: if stage == Stage::Approval && !entries.is_empty() {
            ArgBody::KeyValues(
                entries
                    .iter()
                    .map(|e| KeyValue {
                        label: e.key.clone(),
                        value: e.value.clone(),
                        mono: false,
                        warning: false,
                    })
                    .collect(),
            )
        } else {
            ArgBody::None
        },
        safety_notes: vec![
            "Runs an extension tool; its arguments are sent to the service the extension uses."
                .into(),
        ],
    }
}

/// The argument presentation of a tool at a lifecycle stage.
pub fn present_arguments(
    name: &str,
    kind: ToolKind,
    source: &ArgSource,
    stage: Stage,
    cwd: &str,
) -> ArgPresentation {
    if kind == ToolKind::Extension {
        return extension(source, stage);
    }
    match name {
        "read" => read(source, stage, cwd),
        "bash" => bash(source, stage),
        "python_exec" => python(source, stage, cwd),
        "edit" => edit(source, stage, cwd),
        "write" => write(source, stage, cwd),
        "grep" => grep(source, stage),
        "find" => find(source, stage, cwd),
        "ls" => ls(source, stage, cwd),
        "ask_user" => ask_user(source),
        "quick_script" => quick_script(source, stage),
        "web_fetch" => web_fetch(source, stage),
        "subagent_prompt" | "subagent_status" | "subagent_stop" | "async_bash" => {
            orchestration(name, source)
        }
        "plan_present" => plan_present(source),
        _ => unknown(source, stage),
    }
}

#[cfg(test)]
#[path = "tests/arguments.rs"]
mod tests;
