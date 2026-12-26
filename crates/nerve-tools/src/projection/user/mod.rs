//! What the transcript card shows of a call: bounded arguments and result
//! (`ToolUserProjection`).

mod extension;
mod public;
mod text;
mod tree;

use std::cmp::Ordering;

use nerve_compat::{json, order};
use serde_json::{Map, Value, json};

use self::public::{Limits, NESTED_OMITTED, Pass, image_placeholder};
use self::text::{
    MAX_PREVIEW_CHARS, PREVIEW_COUNT, Preview, first_lines, last_lines, overflow_stats,
};
use self::tree::{Node, object, set};
use super::profiles;
use super::values::{get, js_string};

const MAX_DEPTH: usize = 6;

const DEFAULT_LIMITS: Limits = Limits {
    max_text_bytes: MAX_PREVIEW_CHARS,
    max_depth: MAX_DEPTH,
    max_items: PREVIEW_COUNT,
    max_entries: 128,
};

/// Extension results nest their card data deeper and wider than the default pass keeps.
const EXTENSION_LIMITS: Limits = Limits {
    max_text_bytes: 16 * 1024,
    max_depth: 8,
    max_items: extension::PREVIEW_ITEMS,
    max_entries: 512,
};

/// Every assignment row of `subagent_prompt` survives.
const SUBAGENT_PROMPT_LIMITS: Limits = Limits {
    max_text_bytes: 16 * 1024,
    max_depth: MAX_DEPTH,
    max_items: 10,
    max_entries: 256,
};

/// Head of each sub-agent prompt and of the shared context.
const SUBAGENT_PROMPT_TEXT_CHARS: usize = 1000;

/// A full `ask_user` call survives, with the text budget of its agent result.
fn ask_user_limits() -> Limits {
    Limits {
        max_text_bytes: profiles::inline(nerve_contracts::AgentResultProfileId::HumanResponse)
            .max_bytes,
        max_depth: MAX_DEPTH,
        max_items: 20,
        max_entries: 2048,
    }
}

struct Preliminary {
    args: Node,
    result: Node,
    hidden: usize,
    noun: &'static str,
    direction: &'static str,
    limits: Limits,
    is_extension: bool,
}

fn record(value: &Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

fn first_items(value: &Value) -> (Option<Value>, usize) {
    match value.as_array() {
        Some(items) => (
            Some(items.iter().take(PREVIEW_COUNT).cloned().collect()),
            items.len().saturating_sub(PREVIEW_COUNT),
        ),
        None => (None, 0),
    }
}

fn text_blocks(blocks: &Value) -> Vec<&str> {
    blocks
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| get(block, "type") == "text")
        .filter_map(|block| get(block, "text").as_str())
        .collect()
}

/// The result's text: its content, else its text blocks, else its streams.
fn output_text(result: &Map<String, Value>) -> Option<String> {
    let field = |key: &str| result.get(key).unwrap_or(&Value::Null);
    if let Some(content) = field("content").as_str() {
        return Some(content.to_owned());
    }
    let blocks = text_blocks(field("contentBlocks"));
    if !blocks.is_empty() {
        return Some(blocks.join("\n"));
    }
    let (stdout, stderr) = (field("stdout").as_str(), field("stderr").as_str());
    match (stdout, stderr) {
        (None, None) => None,
        (None | Some(""), stderr) => stderr.map(str::to_owned),
        (stdout, None | Some("")) => stdout.map(str::to_owned),
        (Some(stdout), Some(stderr)) if stdout.ends_with('\n') => Some(format!("{stdout}{stderr}")),
        (Some(stdout), Some(stderr)) => Some(format!("{stdout}\n{stderr}")),
    }
}

/// A block or value without image bytes, cut to the first entries at each level.
fn sanitize(value: &Value, depth: usize) -> Value {
    if !value.is_array() && !value.is_object() {
        return value.clone();
    }
    if depth >= MAX_DEPTH {
        return NESTED_OMITTED.into();
    }
    if let Some(items) = value.as_array() {
        return items
            .iter()
            .take(PREVIEW_COUNT)
            .map(|item| sanitize(item, depth + 1))
            .collect();
    }
    if get(value, "type") == "image" {
        return image_placeholder(|key| value.get(key).cloned());
    }
    let Node::Object(fields) = Node::from(value.clone()) else {
        return value.clone();
    };
    Value::Object(
        fields
            .into_iter()
            .take(PREVIEW_COUNT)
            .map(|(key, _)| {
                let nested = sanitize(get(value, &key), depth + 1);
                (key, nested)
            })
            .collect(),
    )
}

/// The result with `text` as its content, without streams and text blocks.
fn with_text_content(result: &Map<String, Value>, text: Option<&str>) -> Map<String, Value> {
    let Some(text) = text else {
        return record(&sanitize(&Value::Object(result.clone()), 0));
    };
    let mut next = result.clone();
    next.insert("content".to_owned(), text.into());
    next.shift_remove("stdout");
    next.shift_remove("stderr");
    if let Some(blocks) = next.get("contentBlocks").and_then(Value::as_array) {
        let images: Vec<Value> = blocks
            .iter()
            .filter(|block| get(block, "type") == "image")
            .map(|block| image_placeholder(|key| block.get(key).cloned()))
            .collect();
        if images.is_empty() {
            next.shift_remove("contentBlocks");
        } else {
            next.insert("contentBlocks".to_owned(), images.into());
        }
    }
    next
}

/// The head of each text block, for a `read` that has no string content.
fn preview_content_blocks(result: &Map<String, Value>) -> (Value, Preview) {
    let value = Value::Object(result.clone());
    let mut stats = Preview::default();
    let Some(blocks) = result.get("contentBlocks").and_then(Value::as_array) else {
        return (sanitize(&value, 0), stats);
    };
    let next: Vec<Value> = blocks
        .iter()
        .map(|block| {
            if get(block, "type") == "image" {
                return image_placeholder(|key| block.get(key).cloned());
            }
            let text = get(block, "text").as_str();
            let Some(text) = text.filter(|_| get(block, "type") == "text") else {
                return sanitize(block, 0);
            };
            let preview = first_lines(Some(text), PREVIEW_COUNT, MAX_PREVIEW_CHARS);
            stats.hidden_lines += preview.hidden_lines;
            stats.hidden_chars += preview.hidden_chars;
            let mut block = record(block);
            block.insert("text".to_owned(), preview.value.unwrap_or_default().into());
            block.into()
        })
        .collect();
    let mut output = record(&sanitize(&value, 0));
    output.insert("contentBlocks".to_owned(), next.into());
    (output.into(), stats)
}

struct Unknown {
    value: Value,
    hidden_lines: usize,
    hidden_chars: usize,
    hidden_items: usize,
}

/// The preview of a value of unknown shape.
fn preview_unknown(value: &Value, depth: usize, stats: &mut Unknown) -> Value {
    if depth >= MAX_DEPTH {
        stats.hidden_items += 1;
        return NESTED_OMITTED.into();
    }
    match value {
        Value::String(text) => {
            let preview = first_lines(Some(text), PREVIEW_COUNT, MAX_PREVIEW_CHARS);
            stats.hidden_lines += preview.hidden_lines;
            stats.hidden_chars += preview.hidden_chars;
            preview.value.unwrap_or_default().into()
        }
        Value::Array(items) => {
            // Only the item counts of the outermost list and of records are reported.
            let before = stats.hidden_items;
            let output: Value = items
                .iter()
                .take(PREVIEW_COUNT)
                .map(|item| preview_unknown(item, depth + 1, stats))
                .collect();
            stats.hidden_items = before + items.len().saturating_sub(PREVIEW_COUNT);
            output
        }
        Value::Object(_) if get(value, "type") == "image" => {
            image_placeholder(|key| value.get(key).cloned())
        }
        Value::Object(map) => {
            let Node::Object(fields) = Node::from(value.clone()) else {
                return value.clone();
            };
            let output: Map<String, Value> = fields
                .into_iter()
                .take(PREVIEW_COUNT)
                .map(|(key, _)| {
                    let nested = preview_unknown(&map[&key], depth + 1, stats);
                    (key, nested)
                })
                .collect();
            stats.hidden_items += map.len().saturating_sub(PREVIEW_COUNT);
            output.into()
        }
        other => other.clone(),
    }
}

fn unknown(value: &Value) -> Unknown {
    let mut stats = Unknown {
        value: Value::Null,
        hidden_lines: 0,
        hidden_chars: 0,
        hidden_items: 0,
    };
    stats.value = preview_unknown(value, 0, &mut stats);
    stats
}

/// Directories first, then by name. The comparator is not a total order when other kinds
/// mix, so sort like V8 does for short lists: by binary insertion.
fn sort_entries(entries: &[Value]) -> Vec<Value> {
    let compare = |a: &Value, b: &Value| {
        let (kind_a, kind_b) = (a.get("kind"), b.get("kind"));
        if kind_a == kind_b {
            let path = |v: &Value| match get(v, "path") {
                Value::Null => String::new(),
                path => js_string(path),
            };
            order::locale_compare(&path(a), &path(b))
        } else if kind_a.is_some_and(|kind| kind == "directory") {
            Ordering::Less
        } else {
            Ordering::Greater
        }
    };
    let mut sorted: Vec<Value> = Vec::with_capacity(entries.len());
    for entry in entries {
        let (mut low, mut high) = (0, sorted.len());
        while low < high {
            let middle = (low + high) / 2;
            if compare(entry, &sorted[middle]) == Ordering::Less {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        sorted.insert(low, entry.clone());
    }
    sorted
}

/// Drops artifact claims of a producer that are not handles.
fn without_producer_claims(result: &Value) -> Value {
    let details = get(result, "details");
    let limits = get(details, "outputLimits");
    let Some(declared) = get(limits, "artifacts").as_array() else {
        return result.clone();
    };
    let kept: Vec<Value> = declared
        .iter()
        .filter(|artifact| artifact.get("kind").is_some())
        .cloned()
        .collect();
    if kept.len() == declared.len() {
        return result.clone();
    }
    let replace = |map: &mut Map<String, Value>, key: &str, value: Option<Value>| match value {
        Some(value) => {
            map.insert(key.to_owned(), value);
        }
        None => {
            map.shift_remove(key);
        }
    };
    let non_empty = |map: Map<String, Value>| (!map.is_empty()).then_some(Value::Object(map));
    let mut limits = record(limits);
    replace(
        &mut limits,
        "artifacts",
        (!kept.is_empty()).then(|| kept.into()),
    );
    let mut details = record(details);
    replace(&mut details, "outputLimits", non_empty(limits));
    let mut result = record(result);
    replace(&mut result, "details", non_empty(details));
    result.into()
}

fn some(value: &Value) -> Node {
    Node::from(value.clone())
}

fn field(map: &Map<String, Value>, key: &str) -> Node {
    map.get(key).cloned().into()
}

fn text_node(preview: &Preview) -> Node {
    preview.value.clone().map(Value::from).into()
}

fn map_node(map: Map<String, Value>) -> Node {
    some(&Value::Object(map))
}

fn fields(map: Map<String, Value>) -> Vec<(String, Node)> {
    map.into_iter().map(|(k, v)| (k, v.into())).collect()
}

fn mixed(head: &Preview, tail: &Preview) -> &'static str {
    match (head.hidden() > 0, tail.hidden() > 0) {
        (true, true) => "mixed",
        (false, true) => "tail",
        _ => "head",
    }
}

fn preliminary(
    tool_name: &str,
    args: &Map<String, Value>,
    result: &Value,
    raw: &Value,
) -> Preliminary {
    let args_value = Value::Object(args.clone());
    let result_record = record(result);
    let null = Value::Null;
    let result_field = |key: &str| result_record.get(key).unwrap_or(&null);
    let mut p = Preliminary {
        args: some(&args_value),
        result: some(result),
        hidden: 0,
        noun: "lines",
        direction: "head",
        limits: DEFAULT_LIMITS,
        is_extension: false,
    };
    let output = || output_text(&result_record);
    let head = |text: Option<&str>| first_lines(text, PREVIEW_COUNT, MAX_PREVIEW_CHARS);
    let listing = |p: &mut Preliminary, key: &str, noun, value: &Value| {
        let (items, hidden) = first_items(value);
        p.result = Node::Object(object([
            ("details", field(&result_record, "details")),
            ("path", field(&result_record, "path")),
            (key, items.into()),
        ]));
        p.hidden = hidden;
        p.noun = noun;
    };
    match tool_name {
        "read" => {
            if raw.is_object() || raw.is_array() {
                if let Some(content) = result_field("content").as_str() {
                    let preview = head(Some(content));
                    p.result =
                        map_node(with_text_content(&result_record, preview.value.as_deref()));
                    (p.hidden, p.noun) = overflow_stats(&[&preview]);
                } else {
                    let (blocks, stats) = preview_content_blocks(&result_record);
                    p.result = some(&blocks);
                    p.hidden = stats.hidden();
                    p.noun = if stats.hidden_lines > 0 {
                        "lines"
                    } else {
                        "characters"
                    };
                }
            }
        }
        "find" => listing(&mut p, "entries", "files", result_field("entries")),
        "grep" => listing(&mut p, "matches", "matches", result_field("matches")),
        "ls" => {
            let entries = result_field("entries").as_array();
            let sorted = sort_entries(entries.map(Vec::as_slice).unwrap_or_default());
            listing(&mut p, "entries", "entries", &sorted.into());
        }
        "bash" => {
            let command = head(args.get("command").and_then(Value::as_str));
            let mut next = fields(args.clone());
            set(&mut next, "command", text_node(&command));
            p.args = Node::Object(next);
            let output = last_lines(output().as_deref());
            p.result = map_node(with_text_content(&result_record, output.value.as_deref()));
            (p.hidden, p.noun) = overflow_stats(&[&command, &output]);
            p.direction = mixed(&command, &output);
        }
        "quick_script" | "python" | "python_exec" => {
            let code = head(args.get("code").and_then(Value::as_str));
            if code.value.is_some() {
                let mut next = fields(args.clone());
                set(&mut next, "code", text_node(&code));
                p.args = Node::Object(next);
            }
            let output = last_lines(output().as_deref());
            let mut next = with_text_content(&result_record, output.value.as_deref());
            if tool_name == "quick_script" {
                // The card needs the run status, SDK calls and artifacts, which the
                // generic six-key cut would drop.
                let details = record(result_field("details"));
                let kept: Map<String, Value> = [
                    "status",
                    "error",
                    "durationMs",
                    "outputTruncated",
                    "hostCalls",
                    "artifacts",
                ]
                .into_iter()
                .filter_map(|key| details.get(key).map(|v| (key.to_owned(), v.clone())))
                .collect();
                next.insert("details".to_owned(), sanitize(&kept.into(), 0));
            }
            p.result = map_node(next);
            (p.hidden, p.noun) = overflow_stats(&[&code, &output]);
            p.direction = mixed(&code, &output);
        }
        "write" => {
            let content = last_lines(args.get("content").and_then(Value::as_str));
            if content.value.is_some() {
                let mut next = fields(args.clone());
                set(&mut next, "content", text_node(&content));
                p.args = Node::Object(next);
            }
            (p.hidden, p.noun) = overflow_stats(&[&content]);
            p.direction = "tail";
        }
        "edit" => {
            let details = record(result_field("details"));
            let diff = last_lines(details.get("diff").and_then(Value::as_str));
            let output = last_lines(output().as_deref());
            let text_result = with_text_content(&result_record, output.value.as_deref());
            let mut next = object([("details", edit_details(&details, diff.value.as_deref()))]);
            next.extend(
                fields(text_result)
                    .into_iter()
                    .filter(|(key, _)| key != "details"),
            );
            p.result = Node::Object(next);
            (p.hidden, p.noun) = overflow_stats(&[&diff, &output]);
            p.direction = "tail";
        }
        "web_fetch" => {
            let details = record(result_field("details"));
            let text = result_field("content")
                .as_str()
                .map(str::to_owned)
                .or_else(|| {
                    let text = text_blocks(result_field("contentBlocks")).join("\n");
                    (!text.is_empty()).then_some(text)
                });
            let content = first_lines(text.as_deref(), 10, MAX_PREVIEW_CHARS);
            let kept = [
                "url",
                "status",
                "contentType",
                "size",
                "savedTo",
                "converted",
                "outputLimits",
            ]
            .map(|key| (key.to_owned(), field(&details, key)));
            p.result = Node::Object(object([
                ("details", Node::Object(kept.into())),
                ("content", text_node(&content)),
            ]));
            p.hidden = content.hidden();
            p.noun = if content.hidden_lines > 0 {
                "lines"
            } else {
                "characters"
            };
        }
        "async_bash" => {
            let output = last_lines(output().as_deref());
            p.result = map_node(with_text_content(&result_record, output.value.as_deref()));
            (p.hidden, p.noun) = overflow_stats(&[&output]);
            p.direction = "tail";
        }
        "subagent_prompt" | "subagent_status" | "subagent_stop" => {
            let mut texts = Vec::new();
            if tool_name == "subagent_prompt" {
                p.args = subagent_prompt_args(args, &mut texts);
                p.limits = SUBAGENT_PROMPT_LIMITS;
            }
            let output = head(output().as_deref());
            let mut next = object([("details", field(&result_record, "details"))]);
            for (key, value) in with_text_content(&result_record, output.value.as_deref()) {
                set(&mut next, &key, Node::from(value));
            }
            p.result = Node::Object(next);
            texts.push(output);
            (p.hidden, p.noun) = overflow_stats(&texts.iter().collect::<Vec<_>>());
        }
        "plan_present" => {
            let details = record(result_field("details"));
            let review = result_record
                .get("review")
                .filter(|review| !review.is_null())
                .or_else(|| details.get("review"))
                .cloned();
            let review_record = review.as_ref().map(record).unwrap_or_default();
            let content = head(review_record.get("content").and_then(Value::as_str));
            let mut next = fields(result_record.clone());
            if details.get("review").is_some_and(super::values::truthy) {
                let mut rest = details.clone();
                rest.shift_remove("review");
                set(&mut next, "details", map_node(rest));
            }
            let shown = if content.value.is_none() {
                review.into()
            } else {
                let mut shown = fields(review_record.clone());
                set(&mut shown, "content", text_node(&content));
                Node::Object(shown)
            };
            set(&mut next, "review", shown);
            p.result = Node::Object(next);
            (p.hidden, p.noun) = overflow_stats(&[&content]);
        }
        // Human-authored answers are not log snippets; the public pass still bounds them.
        "ask_user" => {}
        _ => {
            if let Some(found) = extension::preview(result) {
                p.args = some(&unknown(&args_value).value);
                p.result = found.result;
                p.hidden = found.hidden;
                p.noun = found.noun;
                p.limits = EXTENSION_LIMITS;
                p.is_extension = true;
            } else {
                let (args, result) = (unknown(&args_value), unknown(result));
                let sum = |f: fn(&Unknown) -> usize| f(&args) + f(&result);
                (p.hidden, p.noun) = match (sum(|u| u.hidden_items), sum(|u| u.hidden_lines)) {
                    (0, 0) => (sum(|u| u.hidden_chars), "characters"),
                    (0, lines) => (lines, "lines"),
                    (items, _) => (items, "items"),
                };
                p.args = some(&args.value);
                p.result = some(&result.value);
            }
        }
    }
    p
}

fn edit_details(details: &Map<String, Value>, diff: Option<&str>) -> Node {
    let whole = |key: &str| {
        details
            .get(key)
            .filter(|v| v.as_f64().is_some_and(|n| n >= 0.0 && n.fract() == 0.0))
    };
    let mut kept = Map::new();
    for key in ["appliedCount", "operationCount"] {
        if let Some(value) = whole(key) {
            kept.insert(key.to_owned(), value.clone());
        }
    }
    if let Some(dry_run) = details.get("dryRun").filter(|v| v.is_boolean()) {
        kept.insert("dryRun".to_owned(), dry_run.clone());
    }
    if let (Some(operations), _) = first_items(details.get("operations").unwrap_or(&Value::Null)) {
        kept.insert("operations".to_owned(), operations);
    }
    if let Some(diff) = diff {
        kept.insert("diff".to_owned(), diff.into());
    }
    map_node(kept)
}

/// Names and profiles first, then the bounded prompt head of each assignment.
fn subagent_prompt_args(args: &Map<String, Value>, texts: &mut Vec<Preview>) -> Node {
    let mut head = |value: Option<&Value>| {
        let preview = first_lines(
            value.and_then(Value::as_str),
            PREVIEW_COUNT,
            SUBAGENT_PROMPT_TEXT_CHARS,
        );
        let node = text_node(&preview);
        texts.push(preview);
        node
    };
    let assignments = args
        .get("assignments")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|entry| {
                    let mut rest = record(entry);
                    let name = field(&rest, "name");
                    let profile = field(&rest, "profile");
                    let prompt = head(rest.get("prompt"));
                    for key in ["name", "profile", "prompt"] {
                        rest.shift_remove(key);
                    }
                    let mut next = object([("name", name), ("profile", profile)]);
                    next.extend(fields(rest));
                    next.push(("prompt".to_owned(), prompt));
                    Node::Object(next)
                })
                .collect()
        });
    let mut rest = args.clone();
    let context = rest.shift_remove("context");
    let mut next = fields(rest);
    if let Some(assignments) = assignments {
        set(&mut next, "assignments", Node::Array(assignments));
    }
    if let Some(context) = context {
        let node = head(Some(&context));
        set(&mut next, "context", node);
    }
    Node::Object(next)
}

/// The reference leaves a last page's next offset out as a key without a value,
/// which its preview cut still counts as hidden behind the six keys it keeps.
fn absent_read_keys(result: &Value) -> usize {
    let details = &result["details"];
    let mode = &details["range"]["mode"];
    let next = if mode == "bytes" {
        "nextByteOffset"
    } else {
        "nextOffset"
    };
    ["range", "truncation"]
        .iter()
        .filter_map(|key| details[*key].as_object())
        // Byte reads cut at the boundary alone, which has no next offset.
        .filter(|object| object.len() >= 6 && !object.contains_key(next) && mode != &Value::Null)
        .count()
}

/// `{ argsPreview, resultPreview, previewOverflow? }` of a finished call. `result` is the
/// result with images replaced by asset references.
pub fn user_projection(tool_name: &str, args: &Map<String, Value>, result: &Value) -> Value {
    let mut public_result = without_producer_claims(result);
    // Delegation, `ask_user` and `async_bash` return JSON text.
    if matches!(tool_name, "ask_user" | "async_bash")
        && let Some(text) = get(&public_result, "content").as_str()
        && !text.is_empty()
        && let Ok(value) = json::parse(text)
    {
        public_result = value;
    }
    let p = preliminary(tool_name, args, &public_result, result);
    let result_first = matches!(
        tool_name,
        "edit" | "write" | "grep" | "find" | "ls" | "async_bash" | "ask_user"
    ) || matches!(
        tool_name,
        "subagent_prompt" | "subagent_status" | "subagent_stop"
    ) || tool_name.starts_with("web_")
        || p.is_extension;
    let mut pass = Pass::new(if tool_name == "ask_user" {
        ask_user_limits()
    } else {
        p.limits
    });
    let first_result = result_first.then(|| pass.project(&p.result, 0));
    let args_preview = pass.project(&p.args, 0);
    let result_preview = first_result.unwrap_or_else(|| pass.project(&p.result, 0));
    if tool_name == "read" {
        pass.hidden_items += absent_read_keys(result);
    }
    let (mut hidden, mut noun) = (p.hidden, p.noun);
    if pass.hidden_items > 0 {
        hidden += pass.hidden_items;
        noun = "items";
    } else if pass.hidden_chars > 0 {
        hidden += pass.hidden_chars;
        noun = "characters";
    }
    let mut projection = json!({
        "argsPreview": args_preview.unwrap_or(Value::Null),
        "resultPreview": result_preview.unwrap_or(Value::Null),
    });
    if hidden > 0 {
        projection["previewOverflow"] =
            json!({ "hidden": hidden, "noun": noun, "direction": p.direction });
    }
    projection
}
