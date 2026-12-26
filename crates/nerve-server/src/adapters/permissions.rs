//! The engine's `Permissions` over area 04's `PermissionSource`, which decides with the
//! policy of `nerve-tools` (`super::policy`).

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use nerve_config::permissions::{
    Admission as Prepared, AdmissionRequest, Decision, NewRule, PermissionSource,
};
use nerve_core::ports::{
    AddRule, Admission, AdmissionDecision, AdmissionInput, Permissions, PortError, PortResult,
};

use super::facts::Facts;

pub struct SourcePermissions {
    pub source: PermissionSource,
    pub facts: Arc<Facts>,
}

fn failed(error: impl std::fmt::Display) -> PortError {
    PortError::new(error.to_string())
}

struct Admitted(Prepared);

impl Admission for Admitted {
    fn check(&self) -> AdmissionDecision {
        match self.0.check() {
            Decision::Stale => AdmissionDecision::Stale,
            Decision::Blocked(request) => AdmissionDecision::Blocked(request),
            Decision::Policy {
                supervision,
                evidence,
            } => AdmissionDecision::Policy {
                supervision,
                evidence,
            },
        }
    }
}

#[async_trait]
impl Permissions for SourcePermissions {
    async fn prepare_admission(&self, input: AdmissionInput) -> PortResult<Box<dyn Admission>> {
        self.facts.refresh().await.map_err(failed)?;
        let prepared = self
            .source
            .prepare(AdmissionRequest {
                tool_call_id: input.tool_call_id,
                conversation_id: input.conversation_id,
                tool_name: input.tool_name,
                args: input.args,
                cwd: input.cwd,
                target: input.target,
                capture_id: input.capture_id,
            })
            .await
            .map_err(failed)?;
        Ok(Box::new(Admitted(prepared)))
    }

    async fn add_rule(&self, rule: AddRule) -> PortResult<()> {
        self.facts.refresh().await.map_err(failed)?;
        self.source
            .add_rule(NewRule {
                scope: rule.scope,
                conversation_id: rule.conversation_id,
                project_dir: PathBuf::from(rule.project_dir),
                rule_set_id: rule.rule_set_id,
                rule: rule.rule,
            })
            .await
            .map_err(failed)
    }
}

#[cfg(test)]
#[path = "tests/random_policy.rs"]
mod random_policy;
