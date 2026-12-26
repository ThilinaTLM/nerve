use std::sync::LazyLock;

use nerve_contracts::{
    IgnoredPermissionSource, PermissionOverlay, PermissionRule, PermissionRuleOrigin,
    PermissionRuleSet, RuleEnforcement, RulePrecedence,
};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use super::PolicyError;

const BUILT_IN: [&str; 5] = [
    include_str!("../../assets/rule-sets/baseline.json"),
    include_str!("../../assets/rule-sets/read_only.json"),
    include_str!("../../assets/rule-sets/supervised.json"),
    include_str!("../../assets/rule-sets/autonomous.json"),
    include_str!("../../assets/rule-sets/planning.json"),
];

static RULE_SETS: LazyLock<Vec<PermissionRuleSet>> = LazyLock::new(|| {
    BUILT_IN
        .iter()
        .map(|text| serde_json::from_str(text).expect("a built-in rule set is valid"))
        .collect()
});

pub fn built_in_rule_sets() -> &'static [PermissionRuleSet] {
    &RULE_SETS
}

pub fn built_in_rule_set(id: &str) -> Option<&'static PermissionRuleSet> {
    RULE_SETS.iter().find(|set| set.id == id)
}

#[derive(Debug, Clone)]
pub struct EffectiveRule {
    pub rule: PermissionRule,
    /// `rule.when` as JSON, which matching reads.
    pub(super) filter: Value,
    pub origin: PermissionRuleOrigin,
    pub source_id: String,
    pub rule_set_id: String,
    pub precedence: RulePrecedence,
}

#[derive(Debug, Clone)]
pub struct EffectivePolicy {
    pub rules: Vec<EffectiveRule>,
    pub active_rule_set_ids: Vec<String>,
    pub selected_rule_set_id: String,
    pub ignored_overlays: Vec<IgnoredPermissionSource>,
    pub snapshot_hash: String,
    pub subagent: bool,
}

pub struct ComposeInput<'a> {
    pub selected: &'a PermissionRuleSet,
    pub user_overlay: Option<&'a PermissionOverlay>,
    pub project_overlay: Option<&'a PermissionOverlay>,
    pub conversation_overlay: Option<&'a PermissionOverlay>,
    pub ignored_overlays: Vec<IgnoredPermissionSource>,
    pub subagent: bool,
}

impl<'a> ComposeInput<'a> {
    pub fn new(selected: &'a PermissionRuleSet) -> Self {
        Self {
            selected,
            user_overlay: None,
            project_overlay: None,
            conversation_overlay: None,
            ignored_overlays: Vec::new(),
            subagent: false,
        }
    }
}

fn precedence(rule: &PermissionRule, origin: PermissionRuleOrigin) -> RulePrecedence {
    let guardrail = rule.enforcement == RuleEnforcement::Guardrail;
    let scope_rank = match origin {
        _ if guardrail => 0,
        PermissionRuleOrigin::Baseline => 0,
        PermissionRuleOrigin::RuleSet => 1,
        PermissionRuleOrigin::User => 2,
        PermissionRuleOrigin::Project => 3,
        PermissionRuleOrigin::Conversation => 4,
    };
    RulePrecedence {
        enforcement_rank: u64::from(guardrail),
        scope_rank,
        priority: rule.priority,
    }
}

fn append(
    entries: &mut Vec<EffectiveRule>,
    rules: &[PermissionRule],
    origin: PermissionRuleOrigin,
    source_id: &str,
    rule_set_id: &str,
) -> Result<(), PolicyError> {
    for rule in rules {
        entries.push(EffectiveRule {
            filter: serde_json::to_value(&rule.when)?,
            rule: rule.clone(),
            origin,
            source_id: source_id.to_owned(),
            rule_set_id: rule_set_id.to_owned(),
            precedence: precedence(rule, origin),
        });
    }
    Ok(())
}

pub fn compose(input: ComposeInput<'_>) -> Result<EffectivePolicy, PolicyError> {
    let ComposeInput {
        selected,
        user_overlay,
        project_overlay,
        conversation_overlay,
        ignored_overlays,
        subagent,
    } = input;
    let baseline = built_in_rule_set("baseline")
        .ok_or_else(|| PolicyError::Request("The baseline rule set is missing.".to_owned()))?;
    let mut entries = Vec::new();
    let mut active = Vec::new();
    if !subagent {
        active.push(baseline.id.clone());
        let origin = PermissionRuleOrigin::Baseline;
        append(
            &mut entries,
            &baseline.rules,
            origin,
            &baseline.id,
            &baseline.id,
        )?;
    }
    if subagent || selected.id != "baseline" {
        active.push(selected.id.clone());
        let origin = PermissionRuleOrigin::RuleSet;
        append(
            &mut entries,
            &selected.rules,
            origin,
            &selected.id,
            &selected.id,
        )?;
    }
    let mut sources = Map::new();
    let mut source = |key: &str, value: Value| {
        sources.insert(key.to_owned(), value);
    };
    if !subagent {
        source("baseline", serde_json::to_value(baseline)?);
    }
    source("selectedRuleSet", serde_json::to_value(selected)?);
    // An overlay applies only to the rule set it was written for, and never to sub-agents.
    for (overlay, origin, name, key) in [
        (
            user_overlay,
            PermissionRuleOrigin::User,
            "user",
            "userOverlay",
        ),
        (
            project_overlay,
            PermissionRuleOrigin::Project,
            "project",
            "projectOverlay",
        ),
        (
            conversation_overlay,
            PermissionRuleOrigin::Conversation,
            "conversation",
            "conversationOverlay",
        ),
    ] {
        let Some(overlay) = overlay.filter(|o| !subagent && o.rule_set_id == selected.id) else {
            continue;
        };
        source(key, serde_json::to_value(overlay)?);
        let source_id = format!("{name}:{}", overlay.rule_set_id);
        append(
            &mut entries,
            &overlay.rules,
            origin,
            &source_id,
            &overlay.rule_set_id,
        )?;
    }
    let rules: Vec<Value> = entries
        .iter()
        .map(|entry| {
            Ok(serde_json::json!({
                "rule": serde_json::to_value(&entry.rule)?,
                "origin": entry.origin,
                "sourceId": entry.source_id,
                "ruleSetId": entry.rule_set_id,
                "precedence": entry.precedence,
            }))
        })
        .collect::<Result<_, serde_json::Error>>()?;
    let snapshot = serde_json::json!({
        "version": 2,
        "subagent": subagent,
        "activeRuleSetIds": active,
        "sources": sources,
        "ignoredOverlays": ignored_overlays,
        "rules": rules,
    });
    Ok(EffectivePolicy {
        rules: entries,
        active_rule_set_ids: active,
        selected_rule_set_id: selected.id.clone(),
        ignored_overlays,
        snapshot_hash: format!("sha256:{}", sha256_hex(&canonical(&snapshot))),
        subagent,
    })
}

/// The policy's `canonicalJson`; stored hashes and rule ids depend on it.
pub(super) fn canonical(value: &Value) -> String {
    nerve_compat::json::canonical_by_locale(value)
}

pub(super) fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
