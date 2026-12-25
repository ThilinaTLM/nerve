//! The `sdk` namespace: `list`, `describe`, `search` and `docs` answer from the
//! registry. All their text in one run shares a budget well below the inline result
//! budget, so the script's own prints still fit.

use super::args::close_matches;
use super::dts::{
    declaration_line, describe_declarations, doc_line, group_methods, methods_at, parse_signature,
    type_pool,
};
use super::error::SdkError;
use super::limits::render_limits;
use super::method::{Handler, PreparedCall, RunEnv};
use super::registry::{MethodSpec, Namespace, SdkMethod};
use crate::script::MethodRisk;
use async_trait::async_trait;
use nerve_compat::{text, utf16};
use regex::Regex;
use serde_json::Value;
use std::sync::atomic::Ordering;
use std::sync::{Arc, LazyLock};

/// Characters of discovery text one run may return before `describe` and `docs` summarise.
const BUDGET: usize = 12_000;
/// A summary may use this much even when the budget is spent.
const SUMMARY_FLOOR: usize = 1_500;
/// One method or one topic is returned in full up to this size, even over budget.
const WHOLE_ITEM: usize = 3_000;
const SEARCH_PAGE: usize = 20;
const SEARCH_LINE: usize = 150;
const NO_MATCH_MAX: usize = 700;

fn spend(env: &RunEnv, text: String) -> String {
    env.discovery_used
        .fetch_add(utf16::len(&text), Ordering::Relaxed);
    text
}

fn remaining(env: &RunEnv) -> usize {
    BUDGET.saturating_sub(env.discovery_used.load(Ordering::Relaxed))
}

/// Why the namespace cannot be used; `None` when it can.
fn unavailable(namespace: &Namespace, env: &RunEnv) -> Option<String> {
    let extension = namespace.extension.as_ref()?;
    let state = env.host.availability.get(&namespace.id)?;
    if state.usable() {
        return None;
    }
    Some(if state.available {
        format!(
            "{} is not enabled. Ask the user to enable it in Settings → Extensions → {}.",
            namespace.id, extension.name
        )
    } else {
        format!(
            "{} is unavailable: {}\nFix: {}",
            namespace.id, state.reason, state.fix
        )
    })
}

fn lookup<'a>(env: &'a RunEnv, id: &str) -> Result<&'a Namespace, SdkError> {
    if let Some(found) = env.registry.namespace(id) {
        return Ok(found);
    }
    let ids: Vec<&str> = env
        .registry
        .namespaces
        .iter()
        .map(|n| n.id.as_str())
        .collect();
    let close = close_matches(id, ids.iter().copied());
    let hint = if close.is_empty() {
        String::new()
    } else {
        format!("Did you mean: {}? ", close.join(", "))
    };
    Err(SdkError::argument(format!(
        "Unknown namespace '{id}'. {hint}Namespaces: {}.",
        ids.join(", ")
    )))
}

fn topic_ids(namespace: &Namespace) -> Vec<&str> {
    namespace.docs.iter().map(|t| t.id.as_str()).collect()
}

fn list(env: &RunEnv) -> String {
    let mut lines = vec![
        "Namespaces (sdk.describe(\"<id>\") for declarations, sdk.docs(\"<id>\") for topics):"
            .to_string(),
    ];
    for namespace in &env.registry.namespaces {
        let state = namespace
            .extension
            .as_ref()
            .and_then(|_| env.host.availability.get(&namespace.id))
            .filter(|state| !state.usable());
        let mut facts = vec![match &namespace.extension {
            None => "built-in".to_string(),
            Some(extension) => namespace
                .attribution()
                .unwrap_or_else(|| format!("{} extension", extension.name)),
        }];
        if state.is_some() {
            facts.push("unavailable".into());
        }
        let count = namespace.methods.len();
        if count > 0 {
            facts.push(format!(
                "{count} method{}",
                if count == 1 { "" } else { "s" }
            ));
        }
        if !namespace.docs.is_empty() {
            facts.push(format!("docs: {}", topic_ids(namespace).join(", ")));
        }
        lines.push(format!(
            "- {} ({}): {}",
            namespace.id,
            facts.join("; "),
            namespace.summary
        ));
        if let Some(state) = state {
            if state.available {
                lines.push("    reason: not enabled".into());
            } else {
                lines.push(format!("    reason: {}", state.reason));
                lines.push(format!("    fix: {}", state.fix));
            }
        }
    }
    lines.join("\n")
}

fn methods_summary(methods: &[&SdkMethod], limit: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut size = 0;
    for (group, entries) in group_methods(methods.iter().copied()) {
        let group = if group.is_empty() {
            "(ungrouped)"
        } else {
            group
        };
        let heading = format!("{group}: {} methods", entries.len());
        size += utf16::len(&heading) + 1;
        lines.push(heading);
        for method in entries {
            let doc = doc_line(method);
            let doc = if doc.is_empty() {
                doc
            } else {
                format!(" — {doc}")
            };
            let line = format!("  {}{doc}", method.full_name());
            let line = utf16::truncate(&line, SEARCH_LINE).to_string();
            if size + utf16::len(&line) + 1 > limit {
                lines.push("  …".into());
                return lines;
            }
            size += utf16::len(&line) + 1;
            lines.push(line);
        }
    }
    lines
}

async fn describe(path: String, env: &RunEnv) -> Result<String, SdkError> {
    let (id, sub) = match path.split_once('.') {
        Some((id, sub)) => (id, Some(sub).filter(|s| !s.is_empty())),
        None => (path.as_str(), None),
    };
    let namespace = lookup(env, id)?;
    if let Some(reason) = unavailable(namespace, env) {
        return Ok(reason);
    }
    let methods = methods_at(namespace, sub);
    if let Some(sub) = sub
        && methods.is_empty()
    {
        let groups: Vec<&str> = group_methods(&namespace.methods)
            .into_iter()
            .map(|(group, _)| group)
            .filter(|g| !g.is_empty())
            .collect();
        let names = namespace.methods.iter().map(|m| m.path.as_str());
        let close = close_matches(sub, groups.iter().copied().chain(names));
        let hint = if close.is_empty() {
            String::new()
        } else {
            let full: Vec<String> = close
                .iter()
                .map(|c| format!("{}.{c}", namespace.id))
                .collect();
            format!("Did you mean: {}? ", full.join(", "))
        };
        let groups = if groups.is_empty() {
            "(none)".to_string()
        } else {
            groups.join(", ")
        };
        return Err(SdkError::argument(format!(
            "{} has no method or group '{sub}'. {hint}Groups: {groups}.",
            namespace.id
        )));
    }
    let pointer = if !namespace.docs.is_empty() && sub.is_none() {
        let calls: Vec<String> = topic_ids(namespace)
            .iter()
            .map(|topic| format!("sdk.docs(\"{topic}\")"))
            .collect();
        format!("// Docs: {}\n", calls.join(", "))
    } else {
        String::new()
    };
    if namespace.methods.is_empty() && namespace.callable.is_none() {
        return Ok(spend(
            env,
            format!(
                "// {}: {}. No method declarations.\n{pointer}",
                namespace.id, namespace.summary
            ),
        ));
    }
    let configured = match (&namespace.configuration, sub) {
        (Some(configuration), None) => configuration
            .read(env)
            .await
            .map(|line| format!("// {line}\n")),
        _ => None,
    };
    let pool = type_pool(&env.registry.namespaces);
    let body = format!(
        "{}{pointer}{}",
        configured.unwrap_or_default(),
        describe_declarations(namespace, &pool, sub)
    );
    let length = utf16::len(&body);
    if (methods.len() == 1 && length <= WHOLE_ITEM) || length <= remaining(env) {
        return Ok(spend(env, body));
    }

    // Over budget: a summary now, the full declarations in a file.
    let name = format!("sdk-{}.d.ts", path.replace('.', "-"));
    let file = env
        .write_artifact(&name, body.as_bytes(), "text/plain")
        .await
        .ok();
    let budget = remaining(env).max(SUMMARY_FLOOR);
    let mut lines = vec![format!(
        "{path}: {} methods, {} KB of declarations, more than the {} KB left of this run's discovery budget.",
        methods.len(),
        length.div_ceil(1000),
        remaining(env) / 1000
    )];
    if let Some(file) = file {
        lines.push(format!(
            "Full declarations: {} (page with read offsets or grep).",
            file.display()
        ));
    }
    lines.push(format!(
        "Narrow it: sdk.describe(\"{0}.<group>\"), sdk.search(\"<words>\", {{ in: \"{0}\" }}).",
        namespace.id
    ));
    lines.extend(methods_summary(&methods, budget.saturating_sub(400)));
    Ok(spend(env, lines.join("\n")))
}

/// Words that carry no meaning for a search.
const FILLER: &str = "a an and are as at be by for from how i in into is it of on or that the this to up via what which with";
/// What a query word found in the path, the doc line or the declaration is worth.
const WEIGHTS: [usize; 3] = [10, 3, 1];
/// Shortest query word that also matches longer words it starts.
const PREFIX_MIN: usize = 4;

static CAMEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\p{Ll})(\p{Lu})").expect("pattern"));
static SEPARATOR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}]+").expect("pattern"));

/// Plural, `-ing`, `-ed` and a trailing `e` removed, so `moves`, `moved` and `move` meet.
fn stem(word: &str) -> String {
    let length = utf16::len(word);
    let cut = |n: usize| word[..word.len() - n].to_string();
    let mut out = if length > 4 && word.ends_with("ies") {
        cut(3) + "y"
    } else if length > 4 && word.ends_with("ing") {
        cut(3)
    } else if length > 3 && (word.ends_with("ed") || word.ends_with("es")) {
        cut(2)
    } else if length > 2 && word.ends_with('s') && !word.ends_with("ss") {
        cut(1)
    } else {
        word.to_string()
    };
    if utf16::len(&out) > 3 && out.ends_with('e') {
        out.pop();
    }
    out
}

fn split_words(text: &str) -> Vec<String> {
    SEPARATOR
        .split(&text.to_lowercase())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

fn words(text: &str) -> Vec<String> {
    split_words(&CAMEL.replace_all(text, "$1 $2"))
        .iter()
        .map(|w| stem(w))
        .collect()
}

/// The query's stemmed words without filler; a query of only filler keeps them.
fn query_terms(query: &str) -> Vec<String> {
    let all = split_words(query);
    let filler: Vec<&str> = FILLER.split(' ').collect();
    let mut kept: Vec<&String> = all
        .iter()
        .filter(|w| !filler.contains(&w.as_str()))
        .collect();
    if kept.is_empty() {
        kept = all.iter().collect();
    }
    let mut terms: Vec<String> = Vec::new();
    for term in kept.iter().map(|w| stem(w)) {
        if !terms.contains(&term) {
            terms.push(term);
        }
    }
    terms
}

fn no_match(query: &str, place: &str, searched: &[&Namespace]) -> String {
    let mut lines = vec![format!(
        "No methods match \"{query}\" in {place}. Method groups:"
    )];
    let mut size = 0;
    let mut first = String::new();
    for namespace in searched {
        let groups: Vec<&str> = group_methods(&namespace.methods)
            .into_iter()
            .map(|(group, _)| group)
            .filter(|g| !g.is_empty())
            .collect();
        if groups.is_empty() {
            continue;
        }
        let line = format!("{}: {}", namespace.id, groups.join(", "));
        if size + utf16::len(&line) > NO_MATCH_MAX {
            lines.push("…".into());
            break;
        }
        if first.is_empty() {
            first = format!("{}.{}", namespace.id, groups[0]);
        }
        size += utf16::len(&line) + 1;
        lines.push(line);
    }
    let first = if first.is_empty() {
        "<namespace>"
    } else {
        &first
    };
    lines.push(format!(
        "Next: sdk.describe(\"{first}\") lists a group's methods; or search again with other words."
    ));
    lines.join("\n")
}

struct Hit {
    line: String,
    score: usize,
    matched: usize,
}

fn search(
    query: &str,
    scope: Option<&str>,
    offset: usize,
    env: &RunEnv,
) -> Result<String, SdkError> {
    let searched: Vec<&Namespace> = match scope {
        Some(scope) => {
            let namespace = lookup(env, scope)?;
            if let Some(reason) = unavailable(namespace, env) {
                return Ok(reason);
            }
            vec![namespace]
        }
        None => env
            .registry
            .namespaces
            .iter()
            .filter(|n| n.callable.is_none() && unavailable(n, env).is_none())
            .collect(),
    };
    let terms = query_terms(query);
    if terms.is_empty() {
        return Err(SdkError::argument(
            "sdk.search needs a query with at least one word.",
        ));
    }
    let mut hits = Vec::new();
    for method in searched.iter().flat_map(|n| &n.methods) {
        let (doc, declaration) = parse_signature(&method.signature);
        let fields = [
            words(&method.full_name()),
            words(doc.unwrap_or_default()),
            words(declaration),
        ];
        let (mut score, mut matched) = (0, 0);
        for term in &terms {
            let prefix = utf16::len(term) >= PREFIX_MIN;
            let found = fields.iter().position(|tokens| {
                tokens
                    .iter()
                    .any(|t| t == term || (prefix && t.starts_with(term.as_str())))
            });
            if let Some(field) = found {
                matched += 1;
                score += WEIGHTS[field];
            }
        }
        if matched == 0 {
            continue;
        }
        let signature = declaration_line(method);
        let signature = if utf16::len(&signature) > SEARCH_LINE {
            format!("{}…", utf16::truncate(&signature, SEARCH_LINE - 1))
        } else {
            signature
        };
        let risk = serde_json::to_value(method.risk).unwrap_or_default();
        hits.push(Hit {
            line: format!("{signature}  [{}]", risk.as_str().unwrap_or_default()),
            score,
            matched,
        });
    }
    let place = scope.unwrap_or("available namespaces");
    let best = hits.iter().map(|h| h.matched).max().unwrap_or(0);
    // A method stays listed when it matches at least 60% of what the best one does.
    hits.retain(|h| h.matched * 5 >= best * 3);
    if hits.is_empty() {
        return Ok(spend(env, no_match(query, place, &searched)));
    }
    hits.sort_by(|a, b| b.matched.cmp(&a.matched).then(b.score.cmp(&a.score)));
    let total = hits.len();
    let page: Vec<String> = hits
        .into_iter()
        .skip(offset)
        .take(SEARCH_PAGE)
        .map(|h| h.line)
        .collect();
    if page.is_empty() {
        return Ok(spend(
            env,
            format!(
                "No more matches: \"{query}\" has {total} in {place}; offset {offset} is past the end."
            ),
        ));
    }
    let end = offset + page.len();
    let mut lines = vec![format!(
        "{total} matches for \"{query}\" in {place} (showing {}-{end}); sdk.describe(\"<path>\") for types:",
        offset + 1
    )];
    lines.extend(page);
    if end < total {
        let scope = scope
            .map(|s| format!("in: {}, ", nerve_compat::json::quote(s)))
            .unwrap_or_default();
        lines.push(format!(
            "next: sdk.search({}, {{ {scope}offset: {end} }})",
            nerve_compat::json::quote(query)
        ));
    }
    Ok(spend(env, lines.join("\n")))
}

fn topic_index(namespace: &Namespace) -> Vec<String> {
    let attribution = namespace
        .attribution()
        .map(|a| format!(" ({a})"))
        .unwrap_or_default();
    namespace
        .docs
        .iter()
        .map(|t| format!("- {}: {}{attribution}", t.id, t.when_to_read))
        .collect()
}

async fn docs(topic: Option<String>, env: &RunEnv) -> Result<String, SdkError> {
    let Some(topic) = topic else {
        let mut lines = vec!["Topics (sdk.docs(\"<topic>\") returns one):".to_string()];
        lines.extend(
            env.registry
                .namespaces
                .iter()
                .filter(|n| unavailable(n, env).is_none())
                .flat_map(topic_index),
        );
        return Ok(spend(env, lines.join("\n")));
    };
    if !topic.contains('/') {
        let namespace = lookup(env, &topic)?;
        if let Some(reason) = unavailable(namespace, env) {
            return Ok(reason);
        }
        if namespace.docs.is_empty() {
            return Ok(spend(
                env,
                format!(
                    "{0} has no doc topics; sdk.describe(\"{0}\") shows its methods.",
                    namespace.id
                ),
            ));
        }
        let mut lines = vec![format!(
            "{} topics (sdk.docs(\"<topic>\") returns one):",
            namespace.id
        )];
        lines.extend(topic_index(namespace));
        return Ok(spend(env, lines.join("\n")));
    }
    let found = env.registry.namespaces.iter().find_map(|n| {
        n.docs
            .iter()
            .find(|t| t.id == topic)
            .map(|entry| (n, entry))
    });
    let Some((owner, entry)) = found else {
        let all: Vec<&str> = env.registry.namespaces.iter().flat_map(topic_ids).collect();
        let close = close_matches(&topic, all.iter().copied());
        let hint = if close.is_empty() {
            String::new()
        } else {
            format!("Did you mean: {}? ", close.join(", "))
        };
        return Err(SdkError::argument(format!(
            "Unknown doc topic '{topic}'. {hint}Topics: {}.",
            all.join(", ")
        )));
    };
    if let Some(reason) = unavailable(owner, env) {
        return Ok(reason);
    }
    let body = render_limits(&entry.text, &env.registry.limits).map_err(SdkError::argument)?;
    let body = match owner.attribution() {
        Some(attribution) => format!("[Source: {attribution}]\n\n{body}"),
        None => body,
    };
    let length = utf16::len(&body);
    if length <= remaining(env).max(WHOLE_ITEM) {
        return Ok(spend(env, body));
    }
    let name = format!("sdk-docs-{}.md", topic.replace('/', "-"));
    let file = env
        .write_artifact(&name, body.as_bytes(), "text/markdown")
        .await
        .ok();
    let limit = remaining(env).max(SUMMARY_FLOOR) - 300;
    // `lastIndexOf` also finds a break that starts at the limit itself.
    let window = utf16::truncate(&body, limit + 2);
    let cut = window.rfind("\n\n").filter(|&at| at > 0);
    let excerpt = match cut {
        Some(at) => &body[..at],
        None => utf16::truncate(&body, limit),
    };
    let file = file
        .map(|f| {
            format!(
                " Full text: {} (page with read offsets or grep).",
                f.display()
            )
        })
        .unwrap_or_default();
    Ok(spend(
        env,
        format!(
            "{excerpt}\n\n[{topic}: first {} of {length} characters; this run's discovery budget is spent.{file}]",
            utf16::len(excerpt)
        ),
    ))
}

enum Sdk {
    List,
    Describe,
    Search,
    Docs,
}

fn required(value: Option<&Value>, name: &str) -> Result<String, SdkError> {
    value
        .and_then(Value::as_str)
        .map(text::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| SdkError::argument(format!("{name} must be a non-empty string.")))
}

type SearchOptions = (String, Option<String>, usize);

fn search_options(args: &[Value]) -> Result<SearchOptions, SdkError> {
    let options = match args.get(1) {
        None | Some(Value::Null) => serde_json::Map::new(),
        Some(Value::Object(options)) => options.clone(),
        Some(_) => {
            return Err(SdkError::argument(
                "sdk.search options must be { in?, offset? }.",
            ));
        }
    };
    if let Some(unknown) = options.keys().find(|k| *k != "in" && *k != "offset") {
        return Err(SdkError::argument(format!(
            "sdk.search has no option '{unknown}'; valid options: in, offset."
        )));
    }
    let offset = match options.get("offset") {
        None => 0,
        Some(value) => value
            .as_f64()
            .filter(|n| n.fract() == 0.0 && *n >= 0.0)
            .ok_or_else(|| SdkError::argument("offset must be a non-negative integer."))?
            as usize,
    };
    let query = required(args.first(), "query")?;
    let scope = match options.get("in") {
        None => None,
        value => Some(required(value, "in")?),
    };
    Ok((query, scope, offset))
}

#[async_trait]
impl Handler for Sdk {
    async fn prepare(&self, args: Vec<Value>, env: &Arc<RunEnv>) -> Result<PreparedCall, SdkError> {
        let (name, max) = match self {
            Self::List => ("list", 0),
            Self::Describe => ("describe", 1),
            Self::Search => ("search", 2),
            Self::Docs => ("docs", 1),
        };
        if args.len() > max {
            return Err(SdkError::argument(format!(
                "sdk.{name} takes at most {max} arguments, got {}.",
                args.len()
            )));
        }
        let env = env.clone();
        let done = |value: Result<String, SdkError>| value.map(Value::String);
        Ok(match self {
            Self::List => {
                PreparedCall::unchecked("sdk", async move { done(Ok(spend(&env, list(&env)))) })
            }
            Self::Describe => {
                let path = required(args.first(), "path")?;
                PreparedCall::unchecked("sdk", async move { done(describe(path, &env).await) })
            }
            Self::Search => {
                let (query, scope, offset) = search_options(&args)?;
                PreparedCall::unchecked("sdk", async move {
                    done(search(&query, scope.as_deref(), offset, &env))
                })
            }
            Self::Docs => {
                let topic = match args.first() {
                    None => None,
                    value => Some(required(value, "topic")?),
                };
                PreparedCall::unchecked("sdk", async move { done(docs(topic, &env).await) })
            }
        })
    }
}

/// The `sdk` namespace.
pub(super) fn namespace() -> Namespace {
    let method = |path: &str, signature: &str, handler: Sdk| {
        let spec = MethodSpec {
            path: path.into(),
            risk: Some(MethodRisk::None),
            signature: signature.into(),
            ..MethodSpec::default()
        };
        SdkMethod::new("sdk", spec, Arc::new(handler))
    };
    Namespace {
        id: "sdk".into(),
        summary: "discovery: list, describe, search, docs".into(),
        methods: vec![
            method(
                "list",
                "/** Every namespace with source, availability (reason and fix when unavailable), method count and doc topics. */ list(): Promise<string>",
                Sdk::List,
            ),
            method(
                "describe",
                "/** TypeScript declarations of a namespace (\"<namespace>\"), group (\"<namespace>.<group>\") or method (\"<namespace>.<group>.<method>\") with the shapes they use. Large output becomes a summary plus a file. */ describe(path: string): Promise<string>",
                Sdk::Describe,
            ),
            method(
                "search",
                "/** Methods matching the most of the query's words (filler and word endings ignored; path matches count most, then doc line, then parameters), best first, 20 per page; `in` limits it to one namespace. */ search(query: string, options?: { in?: string; offset?: number }): Promise<string>",
                Sdk::Search,
            ),
            method(
                "docs",
                "/** Doc topics: no argument lists every topic with when to read it, a namespace (\"<namespace>\") lists its topics, a topic (\"<namespace>/<topic>\") returns its Markdown. */ docs(topic?: string): Promise<string>",
                Sdk::Docs,
            ),
        ],
        ..Namespace::default()
    }
}
