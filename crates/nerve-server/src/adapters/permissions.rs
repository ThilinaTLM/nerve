//! The engine's `Permissions` over the policy of `nerve-tools` (area 07), with
//! the built-in rule sets. Area 04 adds the saved overlays.

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use nerve_contracts::PermissionDecision;
use nerve_core::ports::{
    AddRule, Admission, AdmissionDecision, AdmissionInput, Permissions, PortError, PortResult,
};
use nerve_tools::catalog::Catalog;
use nerve_tools::compat_js::PolicyHost;
use nerve_tools::policy::{
    ComposeInput, NormalizeInput, PermissionRoots, built_in_rule_set, compose, evaluate,
    normalize_request, prepare,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::configuration::RULE_SET;

pub struct PolicyPermissions {
    pub catalog: Arc<Catalog>,
    pub host: PolicyHost,
    pub home: PathBuf,
}

fn failed(error: impl std::fmt::Display) -> PortError {
    PortError::new(error.to_string())
}

fn digest(value: &Value) -> String {
    Sha256::digest(value.to_string().as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

struct Admitted(AdmissionDecision);

impl Admission for Admitted {
    fn check(&self) -> AdmissionDecision {
        self.0.clone()
    }
}

#[async_trait]
impl Permissions for PolicyPermissions {
    async fn prepare_admission(&self, input: AdmissionInput) -> PortResult<Box<dyn Admission>> {
        let catalog = self.catalog.clone();
        let host = self.host.clone();
        let data = self.home.join("data");
        let roots = PermissionRoots {
            project: PathBuf::from(&input.project_dir),
            nerve_home: self.home.clone(),
            plans: data.join("plans"),
            nerve_data: data,
        };
        // Globs run in QuickJS, which blocks.
        let decided = tokio::task::spawn_blocking(move || {
            let selected = built_in_rule_set(RULE_SET)
                .ok_or_else(|| PortError::new("The rule set is missing."))?;
            let policy = compose(ComposeInput::new(selected)).map_err(failed)?;
            let cwd = PathBuf::from(&input.cwd);
            let request = normalize_request(
                &catalog,
                &host,
                NormalizeInput {
                    tool_name: &input.tool_name,
                    args: input.args.clone(),
                    roots: &roots,
                    cwd: Some(&cwd),
                    project_id: None,
                    conversation_id: input.conversation_id.clone(),
                    tool_scope: Some(&input.project_dir),
                    argument_risk: None,
                },
            )
            .map_err(failed)?;
            let prepared = prepare(&host, &policy, &[&request]).map_err(failed)?;
            let result = evaluate(&policy, &request, &prepared)
                .map_err(failed)?
                .map_err(|_| PortError::new("The permission policy changed."))?;
            let decision = match result.decision {
                PermissionDecision::Allow => "allow",
                PermissionDecision::Prompt => "approval",
                PermissionDecision::Deny => "deny",
            };
            let supervision = json!({
                "decision": decision,
                "reason": result.reason,
                "suggestedRules": [],
                "authority": {},
            });
            let evidence = json!({
                "binding": {
                    "toolCallId": input.tool_call_id,
                    "toolName": input.tool_name,
                    "argumentsDigest": digest(&input.args),
                    "executionTargetDigest": digest(&input.target),
                    "policyAuthorityDigest": digest(&policy.snapshot_hash.clone().into()),
                },
                "requestGenerations": {},
                "policyGenerations": {},
            });
            Ok::<_, PortError>(AdmissionDecision::Policy {
                supervision: Box::new(serde_json::from_value(supervision).map_err(failed)?),
                evidence: Box::new(serde_json::from_value(evidence).map_err(failed)?),
            })
        })
        .await
        .map_err(failed)??;
        Ok(Box::new(Admitted(decided)))
    }

    async fn add_rule(&self, _rule: AddRule) -> PortResult<()> {
        Err(PortError::new(
            "Saving permission rules is not available in this build.",
        ))
    }
}
