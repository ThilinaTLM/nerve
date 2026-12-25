use async_trait::async_trait;
use nerve_contracts::ToolRisk;

use super::*;
use crate::agent::testing::{Fixture, fixture};
use crate::permissions::{NewRule, RuleTarget};
use crate::ports::{
    BuiltinToolsInput, ComposedPolicy, ConversationRef, PortResult, ToolFacts, ToolSpec,
};

pub(crate) struct Engine;

/// Denies when an overlay holds a rule, else allows.
struct Policy(usize);

impl ComposedPolicy for Policy {
    fn snapshot_hash(&self) -> &str {
        "hash"
    }
    fn decide(&self, _: PolicyCall<'_>) -> PortResult<Supervision> {
        Ok(serde_json::from_value(json!({
            "decision": if self.0 == 0 { "allow" } else { "deny" },
            "suggestedRules": [],
            "authority": {},
        }))
        .unwrap())
    }
}

fn rule_set(id: &str, decision: &str) -> PermissionRuleSet {
    serde_json::from_value(json!({
        "schemaVersion": 1, "id": id, "name": id, "source": "builtin", "enabled": true,
        "rules": [{"id": "r", "enabled": true, "priority": 0, "enforcement": "overridable",
            "when": {}, "decision": decision}],
    }))
    .unwrap()
}

impl PolicyEngine for Engine {
    fn built_in_rule_sets(&self) -> Vec<PermissionRuleSet> {
        vec![
            rule_set("autonomous", "allow"),
            rule_set("supervised", "prompt"),
        ]
    }
    fn compose(&self, layers: PolicyLayers<'_>) -> PortResult<Arc<dyn ComposedPolicy>> {
        let rules = [layers.user, layers.project, layers.conversation]
            .iter()
            .flatten()
            .map(|overlay| overlay.rules.len())
            .sum();
        Ok(Arc::new(Policy(rules)))
    }
}

pub(crate) struct Fakes;

#[async_trait]
impl ScriptScanner for Fakes {
    async fn scan(&self, _: &Value, _: &Path) -> PortResult<ScriptScan> {
        Ok(ScriptScan {
            risk: ToolRisk::Read,
            admissible: false,
            operations: Vec::new(),
            calls: Vec::new(),
        })
    }
    async fn extension_of(&self, _: &str, _: &Path) -> Option<String> {
        None
    }
}

#[async_trait]
impl BuiltinTools for Fakes {
    async fn definitions(&self, _: BuiltinToolsInput<'_>) -> PortResult<Vec<ToolSpec>> {
        Ok(Vec::new())
    }
    fn known_tools(&self, _: Option<&Path>) -> Vec<ToolFacts> {
        vec![ToolFacts {
            name: "write".into(),
            kind: "core".into(),
            groups: Vec::new(),
            base_risk: "workspace_write".into(),
            primary_arguments: vec!["path".into()],
            target_kinds: Vec::new(),
            extension_id: None,
        }]
    }
}

#[async_trait]
impl ConversationFacts for Fakes {
    async fn conversation(&self, id: &str) -> PortResult<Option<ConversationRef>> {
        Ok(Some(ConversationRef {
            project_id: "p".into(),
            parent_id: id.starts_with("child").then(|| "c1".into()),
        }))
    }
    fn working_directory(&self, _: &str) -> Option<String> {
        None
    }
    async fn children(&self, _: &str) -> PortResult<Vec<String>> {
        Ok(Vec::new())
    }
}

pub(crate) async fn started() -> (Fixture, PermissionSource) {
    let f = fixture().await;
    let document = f.document("coding").await;
    f.service
        .create_conversation("c1", &document, Fence::new())
        .await
        .unwrap();
    let source = PermissionSource::new(PermissionDependencies {
        files: f.service.files().clone(),
        agents: f.service.clone(),
        conversations: Arc::new(Fakes),
        engine: Arc::new(Engine),
        scanner: Arc::new(Fakes),
        tools: Arc::new(Fakes),
        request_generations: Arc::new(|_| None),
    });
    (f, source)
}

fn request() -> AdmissionRequest {
    AdmissionRequest {
        tool_call_id: "call".into(),
        conversation_id: "c1".into(),
        tool_name: "write".into(),
        args: json!({"path": "a"}),
        cwd: "/".into(),
        target: json!({}),
        capture_id: None,
    }
}

fn decision(admission: &Admission) -> SupervisionDecision {
    match admission.check() {
        Decision::Policy { supervision, .. } => supervision.decision,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_saved_rule_makes_prepared_admissions_stale_and_applies_next() {
    let (f, source) = started().await;
    let before = source.prepare(request()).await.unwrap();
    assert_eq!(decision(&before), SupervisionDecision::Allow);
    source.validate("autonomous").await.unwrap();
    assert!(source.validate("supervised").await.is_err());

    let rule = json!({"id": "no-write", "enabled": true, "priority": 1,
        "enforcement": "overridable", "when": {"toolNames": ["write"]}, "decision": "deny"});
    source
        .add_rule(NewRule {
            scope: "conversation".into(),
            conversation_id: "c1".into(),
            project_dir: f.project.clone(),
            rule_set_id: "autonomous".into(),
            rule,
        })
        .await
        .unwrap();
    assert!(matches!(before.check(), Decision::Stale));
    let after = source.prepare(request()).await.unwrap();
    assert_eq!(decision(&after), SupervisionDecision::Deny);
}

#[tokio::test]
async fn an_untrusted_user_overlay_blocks_and_an_invalid_one_keeps_the_loaded_version() {
    let (f, source) = started().await;
    let path = f
        .service
        .files()
        .paths
        .user_config_dir()
        .join("permissions.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, r#"{"schemaVersion":2,"overlays":[]}"#).unwrap();
    let blocked = source.prepare(request()).await.unwrap();
    assert!(matches!(blocked.check(), Decision::Blocked(_)));

    let target = RuleTarget {
        scope: "user".into(),
        project_id: None,
        rule_set_id: "autonomous".into(),
    };
    let rule = json!({"id": "ask", "enabled": true, "priority": 0,
        "enforcement": "overridable", "when": {}, "decision": "allow"});
    let saved = source.save_rule(&target, None, &rule).await.unwrap();
    assert_eq!(
        saved["userOverlays"]["overlays"][0]["rules"][0]["id"],
        "ask"
    );
    assert!(source.save_rule(&target, None, &rule).await.is_err());
    let deleted = source.delete_rule(&target, "ask".into()).await.unwrap();
    assert_eq!(deleted["userOverlays"]["overlays"], json!([]));

    std::fs::write(&path, "{broken").unwrap();
    let reports = source.check(None).await;
    assert_eq!(reports[0].diagnostics[0]["code"], "malformed-json");
}
