//! Rule sets and permission overlays. The permission source validates; this words its
//! reports. Port of `permission-provider.ts`.

use std::path::PathBuf;

use async_trait::async_trait;
use nerve_contracts::{TrustState, TrustedResourceKind};
use serde_json::{Value, json};

use super::agent::explain;
use super::findings::{Approval, Finding, resources_from_findings};
use super::{ResourceContext, ResourceProvider};
use crate::error::Result;
use crate::permissions::{FileReport, PermissionSource};

pub const PERMISSIONS_PAGE: &str = "Settings → Permissions";

pub struct PermissionResources(pub PermissionSource);

/// The user scope is the user overlay plus every rule set; a project has its overlay.
fn paths(context: &ResourceContext) -> Option<Vec<PathBuf>> {
    context.project_scope.then(|| {
        let directory = context.project_directory.clone().unwrap_or_default();
        vec![directory.join(".nerve/config/permissions.json")]
    })
}

impl PermissionResources {
    /// The decision a report's file waits for, and whether it was declined.
    fn approval(&self, context: &ResourceContext, report: &FileReport) -> Option<bool> {
        let digest = report.content_digest.as_deref()?;
        let identity = &report.identity;
        if identity.scope == "conversation" {
            return None;
        }
        let kind = if identity.kind == "rule-set" {
            TrustedResourceKind::PermissionRuleSet
        } else {
            TrustedResourceKind::Permissions
        };
        let project = context
            .project_id
            .as_deref()
            .filter(|_| identity.scope == "project");
        let state =
            self.0
                .files()
                .trust
                .state(kind, project, &report.path.to_string_lossy(), digest);
        (state != TrustState::Trusted).then_some(state == TrustState::Declined)
    }

    fn resources(
        &self,
        context: &ResourceContext,
        reports: Vec<FileReport>,
        all: bool,
    ) -> Vec<Value> {
        let builtin: Vec<String> = self
            .0
            .built_in_rule_sets()
            .into_iter()
            .map(|rules| rules.id)
            .collect();
        let mut found = Vec::new();
        for report in reports {
            let approval = self.approval(context, &report);
            let shown = if all {
                report.exists
            } else {
                !report.diagnostics.is_empty() || approval.is_some()
            };
            if report.identity.scope != context.scope() || !shown {
                continue;
            }
            let document = &report.identity.document;
            let finding = Finding {
                kind: report.identity.kind,
                id: match document.strip_prefix("rule-set:") {
                    Some(id) => id.to_owned(),
                    None if document == "rule-sets" => "(folder)".to_owned(),
                    None => document.clone(),
                },
                scope: report.identity.scope.to_owned(),
                path: Some(report.path.to_string_lossy().into_owned()),
                previous_version_active: report.previous_version_active,
                ..Finding::default()
            };
            let mut findings = vec![Finding {
                approval: approval.map(|_| Approval::trust(PERMISSIONS_PAGE)),
                declined: approval == Some(true),
                ..finding.clone()
            }];
            for mut diagnostic in report.diagnostics.iter().cloned() {
                if diagnostic["level"] == "error" {
                    let code = diagnostic["code"].as_str().unwrap_or_default();
                    let message = explain(code, diagnostic["message"].as_str());
                    diagnostic["message"] = message.into();
                }
                findings.push(Finding {
                    diagnostic: Some(diagnostic),
                    ..finding.clone()
                });
            }
            for mut resource in resources_from_findings(findings) {
                if let Some(rules) = &report.rule_set
                    && resource["state"] == "active"
                {
                    if builtin.iter().any(|id| rules["id"] == id.as_str()) {
                        resource["state"] = "shadowed".into();
                        resource["shadowedBy"] = "builtin".into();
                    } else if rules["enabled"] == false {
                        resource["state"] = "disabled".into();
                    }
                }
                found.push(resource);
            }
        }
        found
    }
}

#[async_trait]
impl ResourceProvider for PermissionResources {
    fn kind(&self) -> &'static str {
        "rule-set"
    }

    async fn list(&self, context: &ResourceContext) -> Result<Vec<Value>> {
        let mut found = Vec::new();
        if !context.project_scope {
            for rules in self.0.built_in_rule_sets() {
                found.push(json!({
                    "kind": "rule-set",
                    "id": rules.id,
                    "scope": "builtin",
                    "state": "active",
                    "diagnostics": [],
                }));
            }
        }
        let reports = self.0.loaded(paths(context).as_deref()).await;
        found.extend(self.resources(context, reports, true));
        Ok(found)
    }

    async fn check(&self, context: &ResourceContext) -> Result<Vec<Value>> {
        let reports = self.0.check(paths(context).as_deref()).await;
        Ok(self.resources(context, reports, false))
    }

    async fn reload(&self, context: &ResourceContext) -> Result<Vec<Value>> {
        let reports = self.0.reload(paths(context).as_deref()).await;
        Ok(self.resources(context, reports, false))
    }
}
