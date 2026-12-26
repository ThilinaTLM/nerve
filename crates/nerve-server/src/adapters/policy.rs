//! `nerve-config`'s `PolicyEngine` over the policy of `nerve-tools` (area 07).
//! Port of the `evaluate` closure of `scoped-permission-source.ts`.

use std::path::PathBuf;
use std::sync::Arc;

use nerve_config::ports::{
    ComposedPolicy, PolicyCall, PolicyEngine, PolicyLayers, PortError, PortResult, ScriptCall,
    ScriptScan,
};
use nerve_contracts::{PermissionEvaluationResult, PermissionRuleSet, Supervision, ToolRisk};
use nerve_tools::catalog::Catalog;
use nerve_tools::compat_js::PolicyHost;
use nerve_tools::policy::{
    self, ComposeInput, EffectivePolicy, NormalizeInput, OperationRisk, PermissionRequest,
    PermissionRoots, compose_script_admission, evaluate, normalize_request, operation_request,
    prepare,
};
use serde_json::{Value, json};

pub struct ToolsPolicy {
    pub catalog: Arc<Catalog>,
    pub host: PolicyHost,
}

fn failed(error: impl std::fmt::Display) -> PortError {
    PortError(error.to_string())
}

impl PolicyEngine for ToolsPolicy {
    fn check(&self, call: PolicyCall<'_>) -> PortResult<()> {
        // Which rule set composes does not change how a call is derived.
        let rules = policy::built_in_rule_sets();
        let selected = rules
            .first()
            .ok_or_else(|| failed("no built-in rule set"))?;
        let composed = Composed {
            catalog: self.catalog.clone(),
            host: self.host.clone(),
            policy: policy::compose(ComposeInput::new(selected)).map_err(failed)?,
        };
        composed.request(&call).map(drop)
    }

    fn built_in_rule_sets(&self) -> Vec<PermissionRuleSet> {
        policy::built_in_rule_sets().to_vec()
    }

    fn compose(&self, layers: PolicyLayers<'_>) -> PortResult<Arc<dyn ComposedPolicy>> {
        let policy = policy::compose(ComposeInput {
            user_overlay: layers.user,
            project_overlay: layers.project,
            conversation_overlay: layers.conversation,
            ..ComposeInput::new(layers.selected)
        })
        .map_err(failed)?;
        Ok(Arc::new(Composed {
            catalog: self.catalog.clone(),
            host: self.host.clone(),
            policy,
        }))
    }
}

struct Composed {
    catalog: Arc<Catalog>,
    host: PolicyHost,
    policy: EffectivePolicy,
}

fn operation_risk(risk: &Value) -> PortResult<OperationRisk> {
    Ok(match risk.as_str() {
        Some("none") => OperationRisk::None,
        Some("read") => OperationRisk::Read,
        Some("external_read") => OperationRisk::ExternalRead,
        Some("write") => OperationRisk::Write,
        Some("external_write") => OperationRisk::ExternalWrite,
        Some("destructive") => OperationRisk::Destructive,
        _ => return Err(PortError(format!("Unknown operation risk: {risk}"))),
    })
}

fn operation_tool_risk(risk: OperationRisk) -> ToolRisk {
    match risk {
        OperationRisk::None | OperationRisk::Read => ToolRisk::Read,
        OperationRisk::Write => ToolRisk::WorkspaceWrite,
        OperationRisk::ExternalWrite => ToolRisk::ExternalWrite,
        OperationRisk::Destructive => ToolRisk::Destructive,
        OperationRisk::ExternalRead => ToolRisk::ExternalRead,
    }
}

/// The calls of a script by operation, with their known targets.
fn summarize(calls: &[ScriptCall]) -> Vec<Value> {
    let mut summaries: Vec<(&str, Vec<&str>, bool, usize)> = Vec::new();
    for call in calls {
        let index = summaries
            .iter()
            .position(|(operation, ..)| *operation == call.operation)
            .unwrap_or_else(|| {
                summaries.push((&call.operation, Vec::new(), true, 0));
                summaries.len() - 1
            });
        let (_, targets, known, count) = &mut summaries[index];
        *count += 1;
        match &call.targets {
            None => *known = false,
            Some(found) => {
                for target in found {
                    if !targets.contains(&target.as_str()) {
                        targets.push(target);
                    }
                }
            }
        }
    }
    summaries
        .into_iter()
        .map(|(operation, targets, known, count)| {
            json!({"operation": operation, "targets": targets, "targetsKnown": known, "count": count})
        })
        .collect()
}

impl Composed {
    fn quick_script_call(
        &self,
        call: &PolicyCall<'_>,
        operation: &policy::ScriptCall,
    ) -> PortResult<PermissionRequest> {
        let script = self.catalog.require("quick_script", None).map_err(failed)?;
        Ok(operation_request(
            &script.permission_metadata,
            operation,
            call.conversation_id,
            Some(call.project_id),
        ))
    }

    fn request(&self, call: &PolicyCall<'_>) -> PortResult<PermissionRequest> {
        if call.nested_operation {
            let operation = ScriptCall {
                operation: call.args["operation"].as_str().unwrap_or_default().into(),
                risk: call.args["risk"].clone(),
                targets: Some(
                    serde_json::from_value(call.args["targets"].clone()).map_err(failed)?,
                ),
                extension_id: call.args["extensionId"].as_str().map(str::to_owned),
            };
            return self.quick_script_call(call, &converted(&operation)?);
        }
        let roots = PermissionRoots {
            project: call.roots.project.clone(),
            nerve_home: call.roots.nerve_home.clone(),
            nerve_data: call.roots.nerve_data.clone(),
            plans: call.roots.plans.clone(),
        };
        let project_dir = call.project_dir.to_string_lossy();
        let cwd = PathBuf::from(call.cwd);
        normalize_request(
            &self.catalog,
            &self.host,
            NormalizeInput {
                tool_name: call.tool_name,
                args: call.args.clone(),
                roots: &roots,
                cwd: Some(&cwd),
                project_id: Some(call.project_id.to_owned()),
                conversation_id: call.conversation_id.to_owned(),
                tool_scope: Some(&project_dir),
                argument_risk: call.script.map(|scan| scan.risk),
            },
        )
        .map_err(failed)
    }

    /// The direct decision, or that of a script whose complete scan lets operation rules
    /// decide.
    fn evaluate(
        &self,
        call: &PolicyCall<'_>,
        request: &PermissionRequest,
    ) -> PortResult<PermissionEvaluationResult> {
        let calls = match call.script {
            Some(scan) if scan.admissible => scan
                .calls
                .iter()
                .map(|found| {
                    let found = converted(found)?;
                    let request = self.quick_script_call(call, &found)?;
                    Ok((found, request))
                })
                .collect::<PortResult<Vec<_>>>()?,
            _ => Vec::new(),
        };
        let mut requests = vec![request];
        requests.extend(calls.iter().map(|(_, request)| request));
        let prepared = prepare(&self.host, &self.policy, &requests).map_err(failed)?;
        let changed = |_| PortError("The permission policy changed.".into());
        let direct = evaluate(&self.policy, request, &prepared)
            .map_err(failed)?
            .map_err(changed)?;
        if calls.is_empty() {
            return Ok(direct);
        }
        Ok(
            compose_script_admission(&self.policy, direct, &calls, &prepared)
                .map_err(failed)?
                .map_err(changed)?
                .result,
        )
    }
}

fn converted(call: &ScriptCall) -> PortResult<policy::ScriptCall> {
    Ok(policy::ScriptCall {
        operation: call.operation.clone(),
        risk: operation_risk(&call.risk)?,
        targets: call.targets.clone(),
        extension_id: call.extension_id.clone(),
    })
}

/// The risk the approval shows.
fn effective_risk(
    composed: &Composed,
    call: &PolicyCall<'_>,
    request: &PermissionRequest,
    scan: Option<&ScriptScan>,
) -> PortResult<ToolRisk> {
    if call.nested_operation {
        return operation_risk(&request.args["risk"]).map(operation_tool_risk);
    }
    if let Some(scan) = scan {
        return Ok(scan.risk);
    }
    let project_dir = call.project_dir.to_string_lossy();
    let definition = composed
        .catalog
        .require(call.tool_name, Some(&project_dir))
        .map_err(failed)?;
    Ok(composed
        .catalog
        .classify_risk(&composed.host, &definition, &request.args))
}

impl ComposedPolicy for Composed {
    fn snapshot_hash(&self) -> &str {
        &self.policy.snapshot_hash
    }

    fn decide(&self, call: PolicyCall<'_>) -> PortResult<Supervision> {
        let request = self.request(&call)?;
        let result = self.evaluate(&call, &request)?;
        let risk = effective_risk(self, &call, &request, call.script)?;
        let mut supervision = json!({
            "decision": match result.decision {
                nerve_contracts::PermissionDecision::Allow => "allow",
                nerve_contracts::PermissionDecision::Prompt => "approval",
                nerve_contracts::PermissionDecision::Deny => "deny",
            },
            "effectiveRisk": risk,
            "reason": result.reason,
            "matchedRule": result.winning_rule,
            "suggestedRules": result.suggested_rules,
            "authority": {},
        });
        if let Some(scan) = call.script.filter(|scan| !scan.calls.is_empty()) {
            supervision["operations"] = summarize(&scan.calls).into();
        }
        serde_json::from_value(supervision).map_err(failed)
    }
}

#[cfg(test)]
#[path = "tests/policy.rs"]
mod tests;
