//! One builder per kind of result. `None` means the result does not have that shape.

use std::sync::LazyLock;

use nerve_compat::regex::Regex;
use nerve_compat::{json, utf16};
use nerve_contracts::{
    ExactContinuation, ProjectionCountKind, ToolArtifactRole, ValidatedToolArtifact,
};
use serde_json::{Map, Value};

use super::values::{
    artifact_notice_lines, content_blocks, continuation_text, continuations, count, fallback_text,
    first_number, first_string, format_flat, get, joined_text, js_number, js_string, number, pick,
    string, truthy,
};
use super::{Block, Candidate, Context, Item, measure, profiles};

#[derive(Debug, Clone, Copy)]
pub enum Builder {
    Text,
    Source,
    FileMutation,
    Grep,
    Listing,
    Process,
    WebFetch,
    Human,
    Search,
}

impl Builder {
    pub fn build(self, context: &Context) -> Option<Candidate> {
        match self {
            Self::Text => Some(text(context)),
            Self::Source => source(context),
            Self::FileMutation => Some(file_mutation(context)),
            Self::Grep => grep(context),
            Self::Listing => listing(context),
            Self::Process => process(context),
            Self::WebFetch => Some(web_fetch(context)),
            Self::Human => Some(human(context)),
            Self::Search => Some(search(context)),
        }
    }
}

/// The tool's own artifacts, then the stored payload.
pub fn artifacts(context: &Context) -> Vec<ValidatedToolArtifact> {
    let mut values = context.validated_artifacts.clone();
    if let Some(payload) = &context.complete_payload
        && !values.iter().any(|a| a.id == payload.id)
    {
        values.push(payload.clone());
    }
    values
}

fn candidate(context: &Context, blocks: Vec<Block>) -> Candidate {
    Candidate {
        blocks,
        artifacts: artifacts(context),
        ..Candidate::default()
    }
}

pub fn text(context: &Context) -> Candidate {
    let blocks = content_blocks(&context.result)
        .unwrap_or_else(|| vec![Block::text(fallback_text(&context.result))]);
    candidate(context, blocks)
}

fn source(context: &Context) -> Option<Candidate> {
    let result = &context.result;
    let blocks = content_blocks(result);
    let content = get(result, "content").as_str();
    if blocks.is_none() && content.is_none() {
        return None;
    }
    let details = get(result, "details");
    let range = get(details, "range");
    let truncation = get(details, "truncation");
    let limits = get(get(details, "outputLimits"), "continuation");
    let at = |value: &Value, key| number(get(value, key));
    let next = |key| first_number(&[get(range, key), get(truncation, key), get(limits, key)]);
    let unit = |n: f64| n.max(0.0) as u64;
    let mut continuation = Vec::new();
    if let Some(next_offset) = next("nextOffset") {
        continuation.push(ExactContinuation::Line {
            next_offset: unit(next_offset),
            displayed_start: unit(
                at(range, "returnedStartLine")
                    .or_else(|| at(range, "requestedStartLine"))
                    .unwrap_or(1.0),
            ),
            displayed_end: unit(
                at(range, "returnedEndLine").unwrap_or_else(|| (next_offset - 1.0).max(0.0)),
            ),
            total: unit(at(range, "sourceTotalLines").unwrap_or_else(|| {
                next_offset.max(at(truncation, "originalLines").unwrap_or(next_offset))
            })),
        });
    } else if let Some(next_byte) = next("nextByteOffset") {
        continuation.push(ExactContinuation::Byte {
            next_byte_offset: unit(next_byte),
            displayed_start: unit(
                at(range, "utf8AdjustedStart")
                    .or_else(|| at(range, "returnedByteStart"))
                    .unwrap_or(0.0),
            ),
            displayed_end: unit(
                at(range, "utf8AdjustedEnd")
                    .or_else(|| at(range, "returnedByteEnd"))
                    .unwrap_or(next_byte),
            ),
            total: unit(at(range, "sourceBytes").unwrap_or_else(|| {
                next_byte.max(at(truncation, "originalBytes").unwrap_or(next_byte))
            })),
        });
    }
    let blocks = blocks.unwrap_or_else(|| vec![Block::text(content.unwrap_or_default())]);
    let mut value = candidate(context, blocks);
    value.continuation = continuation;
    Some(value)
}

/// Top groups by count, then `N other <plural> M`.
fn group_counts(keys: &[String], plural: &str) -> (String, usize) {
    const TOP: usize = 3;
    let mut counts: Vec<(&str, usize)> = Vec::new();
    let mut index = std::collections::HashMap::new();
    for key in keys {
        let at = *index.entry(key.as_str()).or_insert(counts.len());
        if at == counts.len() {
            counts.push((key, 0));
        }
        counts[at].1 += 1;
    }
    counts.sort_by_key(|group| std::cmp::Reverse(group.1));
    let mut shown: Vec<String> = counts
        .iter()
        .take(TOP)
        .map(|(key, n)| format!("{key} {n}"))
        .collect();
    if counts.len() > TOP {
        let rest = &counts[TOP..];
        shown.push(format!(
            "{} other {plural} {}",
            rest.len(),
            rest.iter().map(|(_, n)| n).sum::<usize>()
        ));
    }
    (shown.join(", "), counts.len())
}

/// Tells the agent how to narrow a cut listing.
fn narrowing_guidance(
    keys: &[String],
    total: f64,
    title: &str,
    plural: &str,
    advice: &str,
) -> String {
    let (text, groups) = group_counts(keys, plural);
    let scope = if total > keys.len() as f64 {
        format!(" (first {})", keys.len())
    } else {
        String::new()
    };
    if groups > 1 {
        format!("{title}{scope}: {text}. {advice}")
    } else {
        advice.to_owned()
    }
}

fn cut_footer(displayed: usize, total: f64, plural: &str, guidance: &str) -> Option<String> {
    (total > displayed as f64).then(|| {
        format!(
            "Showing {displayed} of {} {plural}. {guidance}",
            js_number(total)
        )
    })
}

fn root_of(result: &Value) -> &str {
    get(result, "path").as_str().unwrap_or(".")
}

/// The count the tool reports, else the items it returned.
fn total_of(result: &Value, key: &str, items: usize) -> f64 {
    let details = get(result, "details");
    first_number(&[
        get(details, key),
        get(details, "total"),
        get(result, "total"),
    ])
    .unwrap_or(items as f64)
}

/// `Root:`, one line per item, then the notes.
fn listed(root: &str, items: &[Item], notes: [Option<&str>; 2]) -> String {
    let mut lines = vec![format!("Root: {root}")];
    lines.extend(items.iter().map(|item| joined_text(&item.blocks)));
    lines.extend(notes.into_iter().flatten().map(str::to_owned));
    lines.retain(|line| !line.is_empty());
    lines.join("\n")
}

fn item(text: String) -> Item {
    Item {
        blocks: vec![Block::text(text)],
    }
}

fn listing(context: &Context) -> Option<Candidate> {
    let result = &context.result;
    let entries = get(result, "entries").as_array()?;
    let root = root_of(result);
    let items: Vec<Item> = entries
        .iter()
        .map(|entry| {
            let path = get(entry, "path")
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| fallback_text(entry));
            let kind = get(entry, "kind")
                .as_str()
                .map(|kind| format!(" ({kind})"))
                .unwrap_or_default();
            item(format!("{path}{kind}"))
        })
        .collect();
    let original = total_of(result, "totalEntries", items.len());
    let guidance = if context.tool_name == "ls" {
        "List a subdirectory or use find with a pattern.".to_owned()
    } else {
        let keys: Vec<String> = entries
            .iter()
            .map(|entry| {
                let path = string(get(entry, "path"));
                match path.split_once('/') {
                    Some((dir, _)) => format!("{dir}/"),
                    None => "./".to_owned(),
                }
            })
            .collect();
        narrowing_guidance(
            &keys,
            original,
            "By dir",
            "dirs",
            "Narrow with path or a tighter pattern.",
        )
    };
    let footer = cut_footer(items.len(), original, "entries", &guidance);
    let text = listed(root, &items, [footer.as_deref(), None]);
    let mut value = candidate(context, vec![Block::text(text)]);
    value.status = vec![Block::text(format!("Root: {root}"))];
    value.noun = Some("entry".to_owned());
    value.guidance = Some(guidance);
    value.counts = vec![count(ProjectionCountKind::Item, original, items.len())];
    value.items = items;
    Some(value)
}

/// Groups ripgrep-style output into one entry per match, so context survives item-aware cuts.
fn attach_context_lines(content: &str, matches: &[String]) -> Option<Vec<String>> {
    let mut groups: Vec<Vec<&str>> = Vec::new();
    let mut pending: Vec<&str> = Vec::new();
    let mut block_start = true;
    let mut next = 0;
    for line in content.split('\n') {
        if line.is_empty() {
            break; // the notes after the listing start with a blank line
        }
        if next < matches.len() && line == matches[next] {
            let mut group = std::mem::take(&mut pending);
            group.push(line);
            groups.push(group);
            block_start = false;
            next += 1;
        } else if line == "--" {
            if let Some(group) = groups.last_mut() {
                group.push(line);
            }
            block_start = true;
        } else if let Some(group) = groups.last_mut()
            && !block_start
        {
            group.push(line);
        } else {
            pending.push(line);
        }
    }
    (next == matches.len()).then(|| {
        groups
            .into_iter()
            .map(|mut group| {
                while group.last() == Some(&"--") {
                    group.pop();
                }
                group.join("\n")
            })
            .collect()
    })
}

/// The executor's one-line note about cut lines carries a copyable `read` call.
static LONG_LINE_NOTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r" cut to \d+ chars\. Next: read \{").expect("the pattern is valid")
});

fn grep(context: &Context) -> Option<Candidate> {
    let result = &context.result;
    let matches = get(result, "matches").as_array()?;
    let root = root_of(result);
    let path_of = |value: &Value| match string(get(value, "path")) {
        "" => root.to_owned(),
        path => path.to_owned(),
    };
    let lines: Vec<String> = matches
        .iter()
        .map(|value| {
            let line = first_number(&[get(value, "line"), get(value, "lineNumber")])
                .map(|line| format!(":{}", js_number(line)))
                .unwrap_or_default();
            let text = match string(get(value, "text")) {
                "" => fallback_text(value),
                text => text.to_owned(),
            };
            format!("{}{line}: {text}", path_of(value))
        })
        .collect();
    let content = string(get(result, "content"));
    let with_context = if number(get(&context.args, "context")).is_some_and(|n| n > 0.0) {
        attach_context_lines(content, &lines)
    } else {
        None
    };
    let items: Vec<Item> = with_context
        .unwrap_or(lines)
        .into_iter()
        .map(item)
        .collect();
    let original = total_of(result, "totalMatches", items.len());
    let keys: Vec<String> = matches.iter().map(path_of).collect();
    let guidance = narrowing_guidance(
        &keys,
        original,
        "By file",
        "files",
        "Narrow with path, glob or a tighter pattern.",
    );
    let footer = cut_footer(items.len(), original, "matches", &guidance);
    let note = content
        .split('\n')
        .find(|line| LONG_LINE_NOTE.find(line).is_some());
    let text = listed(root, &items, [footer.as_deref(), note]);
    let mut value = candidate(context, vec![Block::text(text)]);
    value.status = vec![Block::text(listed(root, &[], [note, None]))];
    value.noun = Some("match".to_owned());
    value.guidance = Some(guidance);
    value.counts = vec![count(ProjectionCountKind::Item, original, items.len())];
    value.items = items;
    Some(value)
}

/// Process output keeps its status whole and cuts the output to a tail-biased view.
fn process(context: &Context) -> Option<Candidate> {
    let result = &context.result;
    let stream = |key| get(result, key).as_str();
    let content = stream("content");
    if stream("stdout").is_none() && stream("stderr").is_none() && content.is_none() {
        return None;
    }
    let details = get(result, "details");
    let status = super::process_footer(
        first_number(&[get(result, "exitCode"), get(details, "exitCode")]),
        None,
        get(result, "signal")
            .as_str()
            .or_else(|| get(details, "signal").as_str()),
        get(details, "timedOut") == &Value::Bool(true)
            || get(result, "timedOut") == &Value::Bool(true),
        number(get(details, "durationMs")),
    );
    let status_included = get(details, "processStatusIncluded") == &Value::Bool(true);
    let body = match content {
        Some(content) => content.to_owned(),
        None => ["stdout", "stderr"]
            .into_iter()
            .filter_map(|key| {
                stream(key)
                    .filter(|text| !text.is_empty())
                    .map(|text| format!("{key}:\n{text}"))
            })
            .collect::<Vec<_>>()
            .join("\n\n"),
    };
    let full = [
        body.as_str(),
        if status_included { "" } else { status.as_str() },
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join("\n");
    let mut value = candidate(context, vec![Block::text(full)]);
    if !status_included {
        value.status = vec![Block::text(status)];
    }
    value.body = Some(body);
    Some(value)
}

/// URL, status, type and size of a fetched response above `body`.
pub fn format_web_fetch_text(details: &Value, body: &str) -> String {
    let mut metadata = Vec::new();
    if let Some(url) = get(details, "url").as_str() {
        metadata.push(format!("URL: {}", sanitize_url(url)));
    }
    let present = |key: &str| details.get(key);
    if let Some(status) = present("status") {
        metadata.push(format!("HTTP status: {}", js_string(status)));
    }
    if let Some(content_type) = get(details, "contentType").as_str() {
        metadata.push(format!("Content-Type: {content_type}"));
    }
    if let Some(size) = present("size") {
        metadata.push(format!("Bytes: {}", js_string(size)));
    }
    metadata.push(
        if get(details, "converted") == &Value::Bool(true) {
            "Converted: markdown"
        } else {
            "Converted: no"
        }
        .to_owned(),
    );
    let metadata = metadata.join("\n");
    if body.is_empty() {
        metadata
    } else {
        format!("{metadata}\n\n{body}")
    }
}

/// Whether a fetched body can be shown whole instead of being saved to a file.
pub fn web_fetch_fits_inline(details: &Value, body: &str) -> bool {
    let measured = measure::measure_text(&format_web_fetch_text(details, body));
    let budget = profiles::inline(nerve_contracts::AgentResultProfileId::NetworkProse);
    measured.bytes <= budget.max_bytes && measured.lines <= budget.max_lines
}

/// Removes credentials and secret-looking query parameters from a URL.
pub fn sanitize_url(value: &str) -> String {
    let Ok(mut url) = url::Url::parse(value) else {
        return value.to_owned();
    };
    let _ = url.set_username("");
    let _ = url.set_password(None);
    const SECRETS: [&str; 7] = [
        "token",
        "key",
        "auth",
        "signature",
        "credential",
        "password",
        "secret",
    ];
    let secret = |name: &str| {
        let name = name.to_ascii_lowercase();
        SECRETS.iter().any(|word| name.contains(word))
    };
    if url.query_pairs().any(|(name, _)| secret(&name)) {
        let kept: Vec<(String, String)> = url
            .query_pairs()
            .filter(|(name, _)| !secret(name))
            .map(|(name, value)| (name.into_owned(), value.into_owned()))
            .collect();
        if kept.is_empty() {
            url.set_query(None);
        } else {
            url.query_pairs_mut().clear().extend_pairs(kept);
        }
    }
    url.to_string()
}

fn web_fetch(context: &Context) -> Candidate {
    let result = &context.result;
    let details = get(result, "details");
    let primary = artifact_notice_lines(&artifacts(context), ToolArtifactRole::PrimaryResult);
    let body = if !primary.is_empty() {
        primary.join("\n")
    } else if get(details, "savedTo").is_string() {
        "Saved response artifact is unavailable for agent inspection.".to_owned()
    } else {
        get(result, "content")
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| fallback_text(result))
    };
    let mut status: Vec<String> = format_web_fetch_text(details, "")
        .split("\n\n")
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    status.extend(primary);
    let mut value = candidate(
        context,
        vec![Block::text(format_web_fetch_text(details, &body))],
    );
    value.status = vec![Block::text(status.join("\n"))];
    value
}

fn object(value: &Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

fn human(context: &Context) -> Candidate {
    let result = &context.result;
    let details = get(result, "details");
    // `ask_user` returns its canonical result as JSON text.
    let answer = get(result, "content")
        .as_str()
        .filter(|content| content.starts_with('{'))
        .and_then(|content| json::parse(content).ok())
        .unwrap_or(Value::Null);
    let response = if truthy(get(&answer, "dismissed")) {
        "The user dismissed the question without answering.".to_owned()
    } else {
        first_string(&[
            get(result, "response"),
            get(result, "feedback"),
            get(result, "answer"),
            get(details, "response"),
            get(details, "feedback"),
            get(details, "answer"),
            get(&answer, "response"),
            get(result, "content"),
        ])
        .map(str::to_owned)
        .unwrap_or_else(|| fallback_text(result))
    };
    let mut merged = object(result);
    merged.extend(object(details));
    merged.extend(object(get(result, "review")));
    let identity = pick(
        &merged,
        &["reviewId", "planPath", "decision", "outcome", "status"],
    );
    let prefix = if identity.is_empty() {
        String::new()
    } else {
        format!("{}\n\n", format_flat(&identity))
    };
    candidate(context, vec![Block::text(format!("{prefix}{response}"))])
}

const SUMMARY_KEYS: [&str; 17] = [
    "title",
    "name",
    "key",
    "id",
    "status",
    "state",
    "type",
    "url",
    "path",
    "email",
    "displayName",
    "snippet",
    "content",
    "summary",
    "done",
    "line",
    "text",
];

/// One numbered line about a value.
fn summary(value: &Value, index: usize) -> String {
    let Some(record) = value.as_object() else {
        return format!("{index}. {}", js_string(value));
    };
    let safe = pick(record, &SUMMARY_KEYS);
    if safe.is_empty() {
        format!("{index}. {}", fallback_text(value))
    } else {
        format!("{index}. {}", format_flat(&safe).replace('\n', " · "))
    }
}

fn search(context: &Context) -> Candidate {
    let result = &context.result;
    let details = get(result, "details");
    let values = [
        get(details, "results"),
        get(result, "results"),
        get(details, "issues"),
        get(details, "pages"),
        get(details, "spaces"),
        get(details, "users"),
        get(details, "boards"),
    ]
    .into_iter()
    .find_map(Value::as_array);
    let Some(values) = values else {
        return text(context);
    };
    let all = artifacts(context);
    let mut header = Vec::new();
    if let Some(query) = first_string(&[
        get(details, "query"),
        get(details, "jql"),
        get(details, "cql"),
        get(result, "query"),
    ]) {
        header.push(format!("Query: {query}"));
    }
    if let Some(answer) = first_string(&[get(details, "answer"), get(result, "answer")]) {
        header.push(answer.to_owned());
    }
    header.extend(artifact_notice_lines(
        &all,
        ToolArtifactRole::SupportingData,
    ));
    let items: Vec<Item> = values
        .iter()
        .take(10)
        .enumerate()
        .map(|(index, value)| item(summary(value, index + 1)))
        .collect();
    let continuation = continuations(details);
    let original = first_number(&[
        get(details, "total"),
        get(details, "issueCount"),
        get(details, "userCount"),
        get(details, "boardCount"),
        get(details, "pageCount"),
        get(details, "spaceCount"),
    ])
    .unwrap_or(values.len() as f64);
    let mut lines = header.clone();
    lines.extend(items.iter().map(|item| joined_text(&item.blocks)));
    lines.push(format!(
        "Showing {} of {} results; {} omitted.",
        items.len(),
        js_number(original),
        js_number((original - items.len() as f64).max(0.0))
    ));
    lines.extend(continuation.iter().map(continuation_text));
    let mut value = candidate(context, vec![Block::text(lines.join("\n\n"))]);
    if !header.is_empty() {
        value.status = vec![Block::text(header.join("\n"))];
    }
    value.noun = Some("result".to_owned());
    value.continuation = continuation;
    value.counts = vec![count(ProjectionCountKind::Item, original, items.len())];
    value.items = items;
    value
}

/// A local file edit or write: the executor's text is the whole result.
fn file_mutation(context: &Context) -> Candidate {
    let result = &context.result;
    let report = get(get(result, "details"), "mutationSummary");
    let content = content_blocks(result).map(|blocks| joined_text(&blocks));
    let Some(content) = content.filter(|content| !content.is_empty()) else {
        return mutation(context);
    };
    let outcome = string(get(report, "outcome"));
    let mut lines = vec![content];
    if !outcome.is_empty() && outcome != "succeeded" {
        lines.push(format!("Outcome: {}", outcome_text(outcome)));
    }
    for warning in get(report, "warnings").as_array().into_iter().flatten() {
        lines.push(format!("Warning: {}", js_string(warning)));
    }
    let text = lines.join("\n");
    let mut value = candidate(context, vec![Block::text(text.clone())]);
    value.status = vec![Block::text(text)];
    value
}

fn outcome_text(outcome: &str) -> &str {
    match outcome {
        "dry_run" => "dry run; operation not performed",
        "partial" => "partially succeeded",
        "" => "completed",
        other => other,
    }
}

fn mutation(context: &Context) -> Candidate {
    let result = &context.result;
    let details = get(result, "details");
    let report = get(details, "mutationSummary");
    let transitions = get(details, "transitions")
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut lines = Vec::new();
    if report.as_object().is_some_and(|map| !map.is_empty()) {
        let operation = match string(get(report, "operation")) {
            "" => context.tool_name.as_str(),
            operation => operation,
        };
        lines.push(format!("Operation: {operation}"));
        lines.push(format!(
            "Outcome: {}",
            outcome_text(string(get(report, "outcome")))
        ));
        for resource in get(report, "resources").as_array().into_iter().flatten() {
            if let Some(identity) = first_string(&[
                get(resource, "key"),
                get(resource, "id"),
                get(resource, "path"),
                get(resource, "url"),
            ]) {
                let kind = match string(get(resource, "kind")) {
                    "" => "resource",
                    kind => kind,
                };
                lines.push(format!("{kind}: {identity}"));
            }
        }
        for warning in get(report, "warnings").as_array().into_iter().flatten() {
            lines.push(format!("Warning: {}", js_string(warning)));
        }
        if let Some(next) = get(report, "nextAction").as_str() {
            lines.push(format!("Next action: {next}"));
        }
        for (key, label) in [
            ("bytesWritten", "Bytes written"),
            ("operationCount", "Operations"),
            ("firstChangedLine", "First changed line"),
        ] {
            if let Some(n) = number(get(details, key)) {
                lines.push(format!("{label}: {}", js_number(n)));
            }
        }
    } else {
        if transitions.is_empty()
            && let Some(content) = content_blocks(result).map(|blocks| joined_text(&blocks))
        {
            lines.push(content);
        }
        let mut merged = object(result);
        merged.extend(object(details));
        let safe = pick(
            &merged,
            &[
                "operation",
                "action",
                "outcome",
                "success",
                "dryRun",
                "path",
                "bytes",
                "bytesWritten",
                "id",
                "key",
                "issueKey",
                "pageId",
                "attachmentId",
                "status",
                "state",
                "version",
                "url",
                "warning",
                "warnings",
                "error",
                "message",
                "mode",
                "planPath",
                "reviewId",
                "operationCount",
                "firstChangedLine",
            ],
        );
        if !safe.is_empty() {
            lines.push(format_flat(&safe));
        }
    }
    let items: Vec<Item> = transitions
        .iter()
        .take(10)
        .enumerate()
        .map(|(index, value)| item(summary(value, index + 1)))
        .collect();
    if !items.is_empty() {
        lines.push("Available transitions:".to_owned());
        lines.extend(items.iter().map(|item| joined_text(&item.blocks)));
    }
    let status: Vec<String> = lines.iter().take(6).cloned().collect();
    lines.retain(|line| !line.is_empty());
    let text = match lines.join("\n") {
        text if text.is_empty() => "Operation completed.".to_owned(),
        text => text,
    };
    let mut value = candidate(context, vec![Block::text(text)]);
    value.status = vec![Block::text(status.join("\n"))];
    if !items.is_empty() {
        value.noun = Some("transition".to_owned());
        value.items = items;
    }
    value
}

/// Cuts a line to the length a model is shown.
pub fn shorten(line: &str, max_units: usize) -> String {
    if utf16::len(line) > max_units {
        format!("{}…", utf16::slice(line, 0, Some(max_units as i64 - 1)))
    } else {
        line.to_owned()
    }
}
