//! `quick_script` SDK operations: each call checked by name and resource.

use std::cmp::Ordering;

use nerve_compat::order::compare_code_units;
use nerve_contracts::{
    PermissionDecision, PermissionEvaluationResult, PermissionRule, RuleEnforcement,
    RulePrecedence, StaticToolRisk,
};
use serde_json::{Map, Value, json};

use super::compose::{EffectivePolicy, sha256_hex};
use super::evaluate::{Prepared, Stale, evaluate};
use super::suggest::escape_glob;
use super::{Operation, PermissionRequest, PolicyError};
use crate::catalog::PermissionMetadata;

const MAX_SUGGESTIONS: usize = 16;

/// The risk of an SDK method, as `quick_script` declares it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperationRisk {
    None,
    Read,
    ExternalRead,
    Write,
    ExternalWrite,
    Destructive,
}

impl OperationRisk {
    fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Read => "read",
            Self::ExternalRead => "external_read",
            Self::Write => "write",
            Self::ExternalWrite => "external_write",
            Self::Destructive => "destructive",
        }
    }

    /// The category rules match. External writes are never `write`, which rule sets may
    /// allow for workspace files.
    fn base_risk(self) -> StaticToolRisk {
        match self {
            Self::None | Self::Read => StaticToolRisk::Read,
            Self::ExternalRead => StaticToolRisk::ExternalRead,
            Self::Write => StaticToolRisk::Write,
            Self::ExternalWrite => StaticToolRisk::ExternalWrite,
            Self::Destructive => StaticToolRisk::Destructive,
        }
    }
}

/// One SDK call a script's scan found.
#[derive(Debug, Clone)]
pub struct ScriptCall {
    pub operation: String,
    pub risk: OperationRisk,
    /// Absent when only known at run time.
    pub targets: Option<Vec<String>>,
    /// The extension that contributes the operation's namespace.
    pub extension_id: Option<String>,
}

/// The request for one operation; `script_metadata` is `quick_script`'s.
pub fn operation_request(
    script_metadata: &PermissionMetadata,
    call: &ScriptCall,
    conversation_id: &str,
    project_id: Option<&str>,
) -> PermissionRequest {
    let targets = call.targets.clone().unwrap_or_default();
    let namespace = call.operation.split('.').next().unwrap_or_default();
    PermissionRequest {
        tool_name: "quick_script".to_owned(),
        args: json!({
            "operation": call.operation,
            "targets": targets,
            "risk": call.risk.as_str(),
        }),
        primary_argument: Some(call.operation.clone().into()),
        targets: if targets.is_empty() {
            vec![json!({ "kind": "whole_tool" })]
        } else {
            targets
                .iter()
                .map(|value| json!({ "kind": "resource", "value": value }))
                .collect()
        },
        project_id: project_id.map(str::to_owned),
        conversation_id: conversation_id.to_owned(),
        operation: Some(Operation {
            namespace: namespace.to_owned(),
            extension_id: call.extension_id.clone(),
            base_risk: call.risk.base_risk(),
        }),
        metadata: script_metadata.clone(),
        argument_risk: None,
        ambiguous_path: false,
    }
}

#[derive(Debug, Clone)]
pub struct ScriptAdmission {
    pub result: PermissionEvaluationResult,
    /// Operation rules decided the script; otherwise `result` is the script-level decision.
    pub by_operations: bool,
}

/// Whether a rule names an operation or a resource, not a risk class or tool group.
pub fn is_operation_rule(rule: &PermissionRule) -> bool {
    let when = serde_json::to_value(&rule.when).unwrap_or_default();
    when.get("primaryArgument").is_some()
        || when["primaryTarget"]["kind"] == "resource"
        || when["targets"]["matcher"]["kind"] == "resource"
}

fn compare_precedence(a: &RulePrecedence, b: &RulePrecedence) -> Ordering {
    a.enforcement_rank
        .cmp(&b.enforcement_rank)
        .then(a.scope_rank.cmp(&b.scope_rank))
        .then(a.priority.cmp(&b.priority))
}

fn label(call: &ScriptCall) -> String {
    let targets = call.targets.as_deref().unwrap_or_default().join(", ");
    [call.operation.as_str(), targets.as_str()]
        .iter()
        .filter(|part| !part.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Composes a script's admission with operation rules. `script` is the script-level
/// decision, `calls` the operations of a complete scan with their requests, all covered by
/// `prepared`.
///
/// - An operation rule (or guardrail) that denies any call denies the script.
/// - Otherwise, when every call is allowed by an operation rule that outranks the
///   script-level rule, the script is allowed by rule.
/// - Anything else keeps the script-level decision, with suggestions for the calls no
///   operation rule allows.
pub fn compose_script_admission(
    policy: &EffectivePolicy,
    script: PermissionEvaluationResult,
    calls: &[(ScriptCall, PermissionRequest)],
    prepared: &Prepared,
) -> Result<Result<ScriptAdmission, Stale>, PolicyError> {
    let done = |result, by_operations| {
        Ok(Ok(ScriptAdmission {
            result,
            by_operations,
        }))
    };
    if calls.is_empty() {
        return done(script, false);
    }
    let mut checked = Vec::new();
    for (call, request) in calls {
        match evaluate(policy, request, prepared)? {
            Ok(result) => checked.push((call, result)),
            Err(stale) => return Ok(Err(stale)),
        }
    }
    let denied = checked.iter().find(|(_, result)| {
        result.decision == PermissionDecision::Deny
            && (is_operation_rule(&result.winning_rule)
                || result.winning_rule_enforcement == RuleEnforcement::Guardrail)
    });
    if let Some((call, result)) = denied {
        let mut result = result.clone();
        result.reason = format!("{}: {}", label(call), result.reason);
        result.suggested_rules.clear();
        return done(result, true);
    }
    if script.decision == PermissionDecision::Allow {
        return done(script, false);
    }
    let allowed_by_rule = |result: &PermissionEvaluationResult| {
        result.decision == PermissionDecision::Allow && is_operation_rule(&result.winning_rule)
    };
    if checked.iter().all(|(_, result)| allowed_by_rule(result)) {
        // The first of the lowest precedence.
        let weakest = checked.iter().min_by(|(_, a), (_, b)| {
            compare_precedence(&a.winning_rule_precedence, &b.winning_rule_precedence)
        });
        if let Some((_, weakest)) = weakest
            && compare_precedence(
                &weakest.winning_rule_precedence,
                &script.winning_rule_precedence,
            ) == Ordering::Greater
        {
            let mut labels: Vec<String> = Vec::new();
            for (call, _) in &checked {
                let label = label(call);
                if !labels.contains(&label) {
                    labels.push(label);
                }
            }
            let mut result = weakest.clone();
            result.reason = format!(
                "Operation rules allow every operation of this script: {}.",
                labels.join("; ")
            );
            result.suggested_rules.clear();
            return done(result, true);
        }
    }
    let mut result = script;
    result.suggested_rules = if result.decision == PermissionDecision::Prompt {
        let open: Vec<&ScriptCall> = checked
            .iter()
            .filter(|(_, result)| !allowed_by_rule(result))
            .map(|(call, _)| *call)
            .collect();
        suggest_operation_rules(&open)?
    } else {
        Vec::new()
    };
    done(result, false)
}

/// Allow rules for the operations of a script, with their exact targets when known. Empty
/// when there are too many to list.
pub fn suggest_operation_rules(calls: &[&ScriptCall]) -> Result<Vec<PermissionRule>, PolicyError> {
    let mut rules: Vec<(String, PermissionRule)> = Vec::new();
    for call in calls {
        let mut targets = call.targets.clone().unwrap_or_default();
        targets.sort_by(|a, b| compare_code_units(a, b));
        targets.dedup();
        let mut when = Map::new();
        when.insert("toolNames".to_owned(), json!(["quick_script"]));
        when.insert(
            "primaryArgument".to_owned(),
            json!({ "operator": "equals", "value": call.operation }),
        );
        if !targets.is_empty() {
            let pattern = match targets.as_slice() {
                [only] => escape_glob(only),
                many => {
                    let parts: Vec<String> = many
                        .iter()
                        .map(|target| escape_glob(target).replace(',', "[,]"))
                        .collect();
                    format!("{{{}}}", parts.join(","))
                }
            };
            when.insert(
                "targets".to_owned(),
                json!({ "quantifier": "all", "matcher": { "kind": "resource", "pattern": pattern } }),
            );
        }
        let when = Value::Object(when);
        let digest = sha256_hex(&nerve_compat::json::stringify_value(&when));
        let id = format!("allow-quick_script-{}", &digest[..16]);
        let on = if targets.is_empty() {
            String::new()
        } else {
            format!(" on {}", targets.join(", "))
        };
        let rule: PermissionRule = serde_json::from_value(json!({
            "id": id,
            "description": format!("Allow {}{on}.", call.operation),
            "enabled": true,
            "priority": 0,
            "enforcement": "overridable",
            "when": when,
            "decision": "allow",
        }))?;
        match rules.iter_mut().find(|(known, _)| *known == id) {
            Some(known) => known.1 = rule,
            None => rules.push((id, rule)),
        }
    }
    if rules.len() > MAX_SUGGESTIONS {
        return Ok(Vec::new());
    }
    Ok(rules.into_iter().map(|(_, rule)| rule).collect())
}
