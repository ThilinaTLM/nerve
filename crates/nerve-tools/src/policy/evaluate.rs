use std::borrow::Cow;
use std::collections::HashMap;
use std::collections::hash_map::Entry;

use nerve_compat::order::locale_compare;
use nerve_contracts::{PermissionDecision, PermissionEvaluationResult};
use nerve_process::shell::Platform;
use serde_json::{Value, json};
use unicode_normalization::UnicodeNormalization;

use super::compose::{EffectivePolicy, EffectiveRule, canonical};
use super::suggest::suggest_rules;
use super::{PermissionRequest, PolicyError};
use crate::compat_js::{JsError, PolicyHost};

/// Longest pattern Node's `matchesGlob` accepts; a longer one never matches.
const MAX_PATTERN_UNITS: usize = 65536;

/// The answers to the glob questions that requests can ask of one policy.
#[derive(Debug, Clone, Default)]
pub struct Prepared {
    policy_hash: String,
    matches: HashMap<(String, String), bool>,
}

/// The preparation was for another policy or request: prepare again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stale;

fn pattern_matches(host: &PolicyHost, value: &str, pattern: &str) -> Result<bool, JsError> {
    let pattern = nerve_compat::text::trim(pattern);
    if pattern.is_empty()
        || pattern.contains(['\r', '\n', '\0'])
        || nerve_compat::utf16::len(pattern) > MAX_PATTERN_UNITS
    {
        return Ok(false);
    }
    // Node ignores case on macOS and Windows.
    host.glob(value, pattern, cfg!(any(target_os = "macos", windows)))
}

/// A value and the glob it is compared with.
type Question<'a> = (Cow<'a, str>, Cow<'a, str>);

/// How a path target and a rule's pattern are compared. On Windows `\` separates folders in
/// a pattern too (suggested rules escape with `[x]`). macOS opens a file by either Unicode
/// form of its name, so both sides are composed.
pub(super) fn target_question<'a>(
    target: &Value,
    value: &'a str,
    pattern: &'a str,
    platform: Platform,
) -> Question<'a> {
    let (value, pattern) = (Cow::Borrowed(value), Cow::Borrowed(pattern));
    if target["kind"] != "path" {
        return (value, pattern);
    }
    match platform {
        Platform::Linux => (value, pattern),
        Platform::MacOs => (value.nfc().collect(), pattern.nfc().collect()),
        Platform::Windows => (value, pattern.replace('\\', "/").into()),
    }
}

/// Every `(value, glob)` a rule's filter can compare for this request.
fn questions<'a>(filter: &'a Value, request: &'a PermissionRequest) -> Vec<Question<'a>> {
    let mut questions = Vec::new();
    let mut ask = |value: Option<&'a str>, matcher: &'a Value| {
        if let (Some(value), Some(pattern)) = (value, matcher.as_str()) {
            questions.push((value.into(), pattern.into()));
        }
    };
    let glob = |matcher: &'a Value| (matcher["operator"] == "glob").then(|| &matcher["value"]);
    if let Some(pattern) = glob(&filter["primaryArgument"]) {
        ask(
            request.primary_argument.as_ref().and_then(Value::as_str),
            pattern,
        );
    }
    for matcher in filter["arguments"].as_array().into_iter().flatten() {
        if let Some(pattern) = glob(matcher) {
            let path = matcher["path"].as_str().unwrap_or_default();
            ask(
                argument_at(&request.args, path).and_then(Value::as_str),
                pattern,
            );
        }
    }
    let mut ask_target = |target: &'a Value, matcher: &'a Value| {
        if let (Some(value), Some(pattern)) = (target_value(target), matcher.as_str()) {
            questions.push(target_question(target, value, pattern, Platform::current()));
        }
    };
    if let Some(target) = request.targets.first() {
        ask_target(target, &filter["primaryTarget"]["pattern"]);
    }
    for target in &request.targets {
        ask_target(target, &filter["targets"]["matcher"]["pattern"]);
    }
    questions
}

/// Answers the glob questions of every enabled rule. It may block: never call it from a
/// database job.
pub fn prepare(
    host: &PolicyHost,
    policy: &EffectivePolicy,
    requests: &[&PermissionRequest],
) -> Result<Prepared, PolicyError> {
    let mut matches = HashMap::new();
    for entry in policy.rules.iter().filter(|entry| entry.rule.enabled) {
        for request in requests {
            for (value, pattern) in questions(&entry.filter, request) {
                let key = (pattern.clone().into_owned(), value.clone().into_owned());
                if let Entry::Vacant(entry) = matches.entry(key) {
                    entry.insert(pattern_matches(host, &value, &pattern)?);
                }
            }
        }
    }
    Ok(Prepared {
        policy_hash: policy.snapshot_hash.clone(),
        matches,
    })
}

/// The decision for a request. Only looks answers up, so it never blocks.
pub fn evaluate(
    policy: &EffectivePolicy,
    request: &PermissionRequest,
    prepared: &Prepared,
) -> Result<Result<PermissionEvaluationResult, Stale>, PolicyError> {
    if prepared.policy_hash != policy.snapshot_hash {
        return Ok(Err(Stale));
    }
    let base_risk = request.base_risk();
    let mut matching: Vec<&EffectiveRule> = Vec::new();
    for entry in policy.rules.iter().filter(|entry| entry.rule.enabled) {
        // A question without an answer never counts as "no match".
        let known = questions(&entry.filter, request)
            .iter()
            .all(|(value, pattern)| {
                prepared
                    .matches
                    .contains_key(&(pattern.to_string(), value.to_string()))
            });
        if !known {
            return Ok(Err(Stale));
        }
        if rule_matches(entry, request, prepared)
            && (entry.rule.decision != PermissionDecision::Allow
                || allow_covers(&entry.filter, request))
        {
            matching.push(entry);
        }
    }
    matching.sort_by(|left, right| {
        let (a, b) = (&left.precedence, &right.precedence);
        b.enforcement_rank
            .cmp(&a.enforcement_rank)
            .then(b.scope_rank.cmp(&a.scope_rank))
            .then(b.priority.cmp(&a.priority))
            .then_with(|| locale_compare(&left.source_id, &right.source_id))
            .then_with(|| locale_compare(&left.rule.id, &right.rule.id))
    });
    let winner = *matching.first().ok_or(PolicyError::NotTotal)?;
    // A rule against some path cannot be checked for a path with another spelling.
    let unchecked = request.ambiguous_path
        && winner.rule.decision == PermissionDecision::Allow
        && policy.rules.iter().any(|entry| {
            entry.rule.enabled
                && entry.rule.decision != PermissionDecision::Allow
                && restricts_paths(&entry.filter)
        });
    let decision = if unchecked {
        PermissionDecision::Prompt
    } else {
        winner.rule.decision
    };
    // An "allow this again" rule would not stop the next question.
    let suggested = if decision == PermissionDecision::Prompt && !unchecked {
        suggest_rules(request, base_risk)?
    } else {
        Vec::new()
    };
    let result = json!({
        "decision": decision,
        "reason": if unchecked { UNCHECKED_PATH.to_owned() } else { reason(winner) },
        "baseRisk": base_risk,
        "normalizedTargets": request.targets,
        "winningRuleId": winner.rule.id,
        "winningRule": serde_json::to_value(&winner.rule)?,
        "winningRuleOrigin": winner.origin,
        "winningRuleSetId": winner.rule_set_id,
        "winningRuleEnforcement": winner.rule.enforcement,
        "winningRulePrecedence": winner.precedence,
        "activeRuleSetIds": policy.active_rule_set_ids,
        "selectedRuleSetId": policy.selected_rule_set_id,
        "ignoredOverlays": policy.ignored_overlays,
        "policySnapshotHash": policy.snapshot_hash,
        "suggestedRules": serde_json::to_value(&suggested)?,
    });
    Ok(Ok(serde_json::from_value(result)?))
}

const UNCHECKED_PATH: &str = "This path can reach a file under another name, so the path rules \
    cannot be checked. Approve it, or use the file's plain path.";

/// Whether the rule selects targets by where they are.
fn restricts_paths(filter: &Value) -> bool {
    [&filter["primaryTarget"], &filter["targets"]["matcher"]]
        .into_iter()
        .any(|matcher| {
            matcher["kind"] == "path"
                || !matcher["root"].is_null()
                || (matcher["kind"].is_null() && !matcher["pattern"].is_null())
        })
}

fn reason(winner: &EffectiveRule) -> String {
    if let Some(description) = winner.rule.description.as_ref().filter(|d| !d.is_empty()) {
        return description.clone();
    }
    let action = match winner.rule.decision {
        PermissionDecision::Allow => "allows",
        PermissionDecision::Prompt => "requires approval for",
        PermissionDecision::Deny => "denies",
    };
    format!(
        "Rule '{}' from {} {action} this request.",
        winner.rule.id, winner.origin
    )
}

/// The filter's list, if present, must contain `value`.
fn includes(list: &Value, value: &str) -> bool {
    list.as_array()
        .is_none_or(|list| list.iter().any(|item| item == value))
}

fn rule_matches(entry: &EffectiveRule, request: &PermissionRequest, prepared: &Prepared) -> bool {
    let filter = &entry.filter;
    let groups = request.groups();
    let glob = |value: &str, pattern: &str| {
        prepared
            .matches
            .get(&(pattern.to_owned(), value.to_owned()))
            == Some(&true)
    };
    let target = |target: &Value, matcher: &Value| target_matches(target, matcher, &glob);
    includes(&filter["toolNames"], &request.tool_name)
        && includes(&filter["toolKinds"], request.metadata.kind.as_str())
        && filter["toolGroups"]
            .as_array()
            .is_none_or(|list| list.iter().any(|g| groups.iter().any(|group| g == group)))
        && includes(&filter["baseRisks"], request.base_risk().as_str())
        && filter
            .get("primaryArgument")
            .is_none_or(|matcher| value_matches(request.primary_argument.as_ref(), matcher, &glob))
        && filter
            .get("primaryTarget")
            .is_none_or(|matcher| request.targets.first().is_some_and(|t| target(t, matcher)))
        && filter.get("targets").is_none_or(|targets| {
            let matcher = &targets["matcher"];
            if targets["quantifier"] == "any" {
                request.targets.iter().any(|t| target(t, matcher))
            } else {
                !request.targets.is_empty() && request.targets.iter().all(|t| target(t, matcher))
            }
        })
        && filter["arguments"].as_array().is_none_or(|matchers| {
            matchers.iter().all(|matcher| {
                let path = matcher["path"].as_str().unwrap_or_default();
                value_matches(argument_at(&request.args, path), matcher, &glob)
            })
        })
}

/// The value at `args.a.b`, through objects only.
fn argument_at<'a>(args: &'a Value, path: &str) -> Option<&'a Value> {
    path.get("args.".len()..)
        .unwrap_or_default()
        .split('.')
        .try_fold(args, |current, key| current.as_object()?.get(key))
}

fn equal(left: &Value, right: &Value) -> bool {
    canonical(left) == canonical(right)
}

fn value_matches(
    value: Option<&Value>,
    matcher: &Value,
    glob: &dyn Fn(&str, &str) -> bool,
) -> bool {
    let expected = &matcher["value"];
    let operator = matcher["operator"].as_str().unwrap_or_default();
    if operator == "exists" {
        return expected.as_bool() == Some(value.is_some());
    }
    let Some(value) = value else {
        return false;
    };
    match operator {
        "equals" => equal(value, expected),
        "not_equals" => !equal(value, expected),
        "in" => {
            (value.is_string() || value.is_number() || value.is_boolean())
                && expected
                    .as_array()
                    .is_some_and(|list| list.iter().any(|item| equal(value, item)))
        }
        "glob" => value
            .as_str()
            .zip(expected.as_str())
            .is_some_and(|(value, pattern)| glob(value, pattern)),
        _ => false,
    }
}

/// What a target pattern is compared with.
fn target_value(target: &Value) -> Option<&str> {
    let key = match target["kind"].as_str()? {
        "path" => "relativePath",
        "url" => "normalizedUrl",
        "agent" => "agentId",
        "resource" => "value",
        _ => return Some("*"),
    };
    target[key].as_str()
}

fn target_matches(target: &Value, matcher: &Value, glob: &dyn Fn(&str, &str) -> bool) -> bool {
    let is_path = target["kind"] == "path";
    let differs = |key: &str| {
        matcher
            .get(key)
            .is_some_and(|expected| target[key] != *expected)
    };
    if differs("kind") || differs("access") {
        return false;
    }
    if (matcher.get("scope").is_some() && (!is_path || differs("scope")))
        || (matcher.get("root").is_some() && (!is_path || differs("root")))
    {
        return false;
    }
    match matcher["pattern"].as_str() {
        None => true,
        Some(pattern) => target_value(target).is_some_and(|value| {
            let (value, pattern) = target_question(target, value, pattern, Platform::current());
            glob(&value, &pattern)
        }),
    }
}

/// Whether an allow rule that matched covers every target of the request.
fn allow_covers(filter: &Value, request: &PermissionRequest) -> bool {
    if filter["targets"]["quantifier"] == "all" {
        return !request.targets.is_empty();
    }
    if filter.get("primaryTarget").is_some() {
        return request.metadata.primary_target_complete;
    }
    true
}
