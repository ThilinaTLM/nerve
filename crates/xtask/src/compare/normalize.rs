//! Replaces what differs from run to run with placeholders, numbered in the
//! order the values first appear. Each side has its own numbering, so equal
//! behaviour gives equal placeholders.

use std::collections::HashMap;

use regex::{Captures, Regex};
use serde_json::{Map, Value};

use super::diff::selects;
use super::scenario::Normalize;

pub struct Normalizer {
    pattern: Regex,
    /// Literal values: the run directory, ports and the like.
    literals: Vec<(String, String)>,
    seen: HashMap<String, String>,
    counts: HashMap<String, usize>,
    used: Vec<bool>,
}

/// Ids (`conv_<ulid>`, `input_evt_<ulid>`), UUIDs, secrets, ISO times and temporary names.
const PATTERN: &str = concat!(
    r"(?P<id>\b(?P<kind>[a-z][a-zA-Z]*(_[a-z]+)*)_[0-9A-HJKMNP-TV-Z]{26}\b)",
    // Prefixed UUIDs (`activity_<uuid>`, `git_<uuid>`).
    r"|(?P<prefixed>\b(?P<prefix>[a-z]+)_[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b)",
    r"|(?P<uuid>\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b)",
    // Launches: `launch_<milliseconds>_<random>`.
    r"|(?P<launch>\blaunch_\d{13}_[a-z0-9]+)",
    r"|(?P<token>\bnt_[A-Za-z0-9_-]{20,})",
    // Paired devices and their credentials.
    r"|(?P<credential>\bnd_dev_[0-9a-f]{16}\.[A-Za-z0-9_-]+)",
    r"|(?P<device>\bdev_[0-9a-f]{16}\b)",
    // Protocol message ids made by a server.
    r"|(?P<message>\bmsg_[0-9a-f]{32}\b)",
    r"|(?P<time>\b\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?(Z|[+-]\d{2}:\d{2}))",
    // As in file names: `2026-01-02T03-04-05-006Z`.
    r"|(?P<stamp>\b\d{4}-\d{2}-\d{2}T\d{2}-\d{2}-\d{2}-\d{3}Z)",
    r"|(?P<compact>\b\d{8}T\d{6}Z)",
    r"|(?P<date>\b\d{4}-\d{2}-\d{2}\b)",
    // How long ago a sub-agent finished.
    r"|(?P<ago>\b\d+s ago\b)",
);

/// Approved difference: the TypeScript server repeats these notices each time it only reads a
/// profile again, the Rust server sends one per change. The set of changed scopes must be equal.
const REPEATED_NOTICES: [&str; 2] = [":agentConfiguration.changed", ":agentProfiles.changed"];

/// Approved difference: a summary takes these from a display cache that fills shortly after a
/// conversation starts, sooner in the Rust server.
const CACHED_SUMMARY: [&str; 4] = [
    "agentProfile",
    "model",
    "permissionRuleSetId",
    "reasoningLevel",
];

/// Lists the notices per conversation, as conversations progress independently. Notices sent
/// before the cache filled get the first value that followed, so a value that never arrives or
/// is lost again still differs. A notice that then only repeats the one before it is left out.
fn settle_summaries(notices: &mut Vec<Value>) {
    const SUMMARY: &str = "/event/data/summary";
    let id = |notice: &Value| {
        notice
            .pointer(SUMMARY)
            .and_then(|summary| summary["id"].as_str())
            .unwrap_or_default()
            .to_owned()
    };
    notices.sort_by_cached_key(id);
    for group in notices.chunk_by_mut(|a, b| id(a) == id(b)) {
        for key in CACHED_SUMMARY {
            let first = group.iter().enumerate().find_map(|(index, notice)| {
                let value = notice.pointer(SUMMARY)?.get(key)?;
                Some((index, value.clone()))
            });
            let Some((index, value)) = first else {
                continue;
            };
            for notice in &mut group[..index] {
                if let Some(Value::Object(summary)) = notice.pointer_mut(SUMMARY) {
                    summary.insert(key.to_owned(), value.clone());
                }
            }
        }
    }
    notices.dedup();
}

/// Adds a live notice, joined with the one before it when both carry the same text further: how
/// often a growing text is sent depends on time. The whole text is still compared.
fn join_piece(mut joined: Vec<Value>, next: Value) -> Vec<Value> {
    let whole = joined.last().and_then(|last| {
        let (old, new) = (last.pointer("/event/data")?, next.pointer("/event/data")?);
        let same = |keys: &[&str]| keys.iter().all(|key| old.pointer(key) == new.pointer(key));
        let text = |data: &Value, key: &str| Some(data.pointer(key)?.as_str()?.to_owned());
        if !same(&["/conversationId", "/delta/type"]) {
            return None;
        }
        if old.get("compaction").is_some() {
            let running = old.pointer("/compaction/status")?.as_str()? == "running";
            let same = same(&["/compaction/id", "/compaction/status"]);
            return (running && same).then(|| last.clone());
        }
        let block = ["/delta/turnId", "/delta/contentIndex"];
        let (key, value) = match old.pointer("/delta/type")?.as_str()? {
            "tool_call_arguments" if same(&block) => {
                let key = "/delta/partialArgsText";
                let grown = text(new, key)?;
                if !grown.starts_with(&text(old, key)?) {
                    return None;
                }
                (key, grown)
            }
            "tool_progress" if same(&["/delta/toolCallId", "/delta/update/stream"]) => {
                let key = "/delta/update/chunk";
                (key, text(old, key)? + &text(new, key)?)
            }
            "assistant_text" | "assistant_thinking" if same(&block) => {
                let key = "/delta/delta";
                (key, text(old, key)? + &text(new, key)?)
            }
            _ => return None,
        };
        let mut whole = next.clone();
        *whole.pointer_mut("/event/data")?.pointer_mut(key)? = Value::String(value);
        Some(whole)
    });
    match whole {
        Some(whole) => *joined.last_mut().expect("a notice before") = whole,
        None => joined.push(next),
    }
    joined
}

/// Keys whose number is a time, a duration or a process id.
fn volatile_number(key: &str) -> Option<&'static str> {
    if key == "pid" || key.ends_with("Pid") || key == "processGroupId" {
        Some("<pid>")
    } else if key == "startTimeTicks" {
        Some("<time>")
    } else if key.ends_with("Ms")
        && ["uration", "lapsed", "ptime", "runMs"]
            .iter()
            .any(|part| key.contains(part))
    {
        Some("<duration>")
    } else if ["At", "atMs", "timestamp", "mtimeMs", "Time"]
        .iter()
        .any(|end| key.ends_with(end))
    {
        Some("<time>")
    } else {
        None
    }
}

impl Normalizer {
    pub fn new(literals: Vec<(String, String)>, rules: usize) -> Self {
        Self {
            pattern: Regex::new(PATTERN).expect("normalization pattern"),
            literals,
            seen: HashMap::new(),
            counts: HashMap::new(),
            used: vec![false; rules],
        }
    }

    pub fn text(&mut self, text: &str) -> String {
        let mut text = text.to_owned();
        for (value, placeholder) in &self.literals {
            text = text.replace(value.as_str(), placeholder);
        }
        let (seen, counts) = (&mut self.seen, &mut self.counts);
        self.pattern
            .replace_all(&text, |found: &Captures| {
                let whole = found[0].to_owned();
                if ["time", "stamp", "compact"]
                    .iter()
                    .any(|group| found.name(group).is_some())
                {
                    return "<time>".to_owned();
                }
                if found.name("ago").is_some() {
                    return "<seconds> ago".to_owned();
                }
                if found.name("date").is_some() {
                    return "<date>".to_owned();
                }
                let kind = match found.name("kind") {
                    Some(kind) => kind.as_str().to_owned(),
                    None if found.name("prefixed").is_some() => found["prefix"].to_owned(),
                    None if found.name("uuid").is_some() => "uuid".to_owned(),
                    None if found.name("launch").is_some() => "launch".to_owned(),
                    None if found.name("device").is_some() => "dev".to_owned(),
                    None if found.name("message").is_some() => "msg".to_owned(),
                    None => "secret".to_owned(),
                };
                seen.entry(whole)
                    .or_insert_with(|| {
                        let count = counts.entry(kind.clone()).or_insert(0);
                        *count += 1;
                        format!("<{kind}#{count}>")
                    })
                    .clone()
            })
            .into_owned()
    }

    /// Normalizes `value`, which is found at `path`, and applies the rules.
    pub fn value(&mut self, value: &Value, path: &str, rules: &[Normalize]) -> Value {
        let mut ignore = false;
        let mut unordered = false;
        let mut last_only = false;
        let mut join = false;
        for (number, rule) in rules.iter().enumerate() {
            if !selects(&rule.at, path) {
                continue;
            }
            self.used[number] = true;
            match rule.rule.as_str() {
                "ignore" => ignore = true,
                "unordered" => unordered = true,
                "lastOnly" => last_only = true,
                "join" => join = true,
                _ => {}
            }
        }
        if ignore {
            return Value::String("<ignored>".to_owned());
        }
        let dropped = |child: &str| {
            rules
                .iter()
                .any(|rule| rule.rule == "drop" && selects(&rule.at, child))
        };
        match value {
            Value::String(text) => Value::String(self.text(text)),
            Value::Array(items) => {
                let items = match items.split_last() {
                    Some((last, _)) if last_only => std::slice::from_ref(last),
                    _ => items,
                };
                let mut out: Vec<Value> = items
                    .iter()
                    .enumerate()
                    .filter_map(|(index, item)| {
                        let child = format!("{path}/{index}");
                        (!dropped(&child)).then(|| self.value(item, &child, rules))
                    })
                    .collect();
                let repeats = REPEATED_NOTICES.iter().any(|name| path.ends_with(name));
                if unordered || repeats {
                    out.sort_by_cached_key(Value::to_string);
                }
                if repeats {
                    out.dedup();
                }
                if join {
                    out = out.into_iter().fold(Vec::new(), join_piece);
                }
                if path.ends_with(":conversation.changed") {
                    settle_summaries(&mut out);
                }
                // Parallel calls progress at the speed of their own work: the steps of each call
                // are compared in order, the order between calls is not.
                if path.ends_with(":conversation.toolCall") {
                    out.sort_by_cached_key(|notice| {
                        notice
                            .pointer("/event/data/toolCall/id")
                            .map(Value::to_string)
                    });
                }
                // The Rust server sends two equal lists that are due together once.
                if path.ends_with(":conversation.asyncBash") {
                    out.dedup();
                }
                Value::Array(out)
            }
            Value::Object(fields) => {
                let mut out = Map::new();
                for (key, item) in fields {
                    let key_out = self.text(key);
                    let child = format!("{path}/{key_out}");
                    if dropped(&child) {
                        continue;
                    }
                    // A process id's start time, as in `linux:780590`.
                    let process =
                        matches!(key.as_str(), "processRef" | "process_ref") && item.is_string();
                    // Each run of a call has a new id; its number would depend on other calls.
                    let claim = key == "executionClaim" && item.is_string();
                    let item = match volatile_number(key) {
                        _ if claim => Value::String("<claim>".to_owned()),
                        _ if process => Value::String("<process>".to_owned()),
                        Some(placeholder) if item.is_number() => {
                            Value::String(placeholder.to_owned())
                        }
                        _ => self.value(item, &child, rules),
                    };
                    out.insert(key_out, item);
                }
                Value::Object(out)
            }
            other => other.clone(),
        }
    }
}

#[cfg(test)]
#[path = "tests/normalize.rs"]
mod tests;
