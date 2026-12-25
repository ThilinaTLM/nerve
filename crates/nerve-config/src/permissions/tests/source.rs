use async_trait::async_trait;
use nerve_contracts::ToolRisk;

use super::*;
use crate::agent::testing::{Fixture, fixture};
use crate::permissions::{NewRule, RuleTarget};
use crate::ports::{
    BuiltinToolsInput, ComposedPolicy, ConversationRef, PortResult, ToolFacts, ToolSpec,
};
use crate::trust::bytes_digest;
use nerve_contracts::{TrustDecision, TrustedResourceKind, TrustedResourceStatus};

pub(crate) struct Engine;

/// The first overlay rule decides, else the selected rule set's.
struct Policy(Value);

impl ComposedPolicy for Policy {
    fn snapshot_hash(&self) -> &str {
        "hash"
    }
    fn decide(&self, _: PolicyCall<'_>) -> PortResult<Supervision> {
        Ok(serde_json::from_value(json!({
            "decision": self.0,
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
            rule_set("read_only", "allow"),
        ]
    }
    fn compose(&self, layers: PolicyLayers<'_>) -> PortResult<Arc<dyn ComposedPolicy>> {
        let rule = [layers.user, layers.project, layers.conversation]
            .iter()
            .flatten()
            .flat_map(|overlay| &overlay.rules)
            .next()
            .unwrap_or(&layers.selected.rules[0]);
        let decision = serde_json::to_value(rule.decision).unwrap();
        Ok(Arc::new(Policy(decision)))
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
        [("write", "workspace_write", "path"), ("bash", "process", "command")]
            .into_iter()
            .map(|(name, risk, argument)| ToolFacts {
                name: name.into(),
                kind: "core".into(),
                groups: Vec::new(),
                base_risk: risk.into(),
                primary_arguments: vec![argument.into()],
                target_kinds: Vec::new(),
                extension_id: None,
            })
            .collect()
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
    let source = source_of(&f);
    (f, source)
}

/// A new source over the same home: what a restart sees.
pub(crate) fn source_of(f: &Fixture) -> PermissionSource {
    PermissionSource::new(PermissionDependencies {
        files: f.service.files().clone(),
        agents: f.service.clone(),
        conversations: Arc::new(Fakes),
        engine: Arc::new(Engine),
        scanner: Arc::new(Fakes),
        tools: Arc::new(Fakes),
        request_generations: Arc::new(|_| None),
    })
}

fn overlay(decision: &str) -> String {
    json!({"schemaVersion": 2, "overlays": [{"ruleSetId": "autonomous", "rules": [
        {"id": "mine", "enabled": true, "priority": 1, "enforcement": "overridable",
         "when": {}, "decision": decision}]}]})
    .to_string()
}

pub(crate) async fn trust(f: &Fixture, kind: TrustedResourceKind, path: &Path, text: &str) {
    let decision = TrustDecision {
        kind,
        project_id: None,
        resource_key: path.to_string_lossy().into_owned(),
        name: None,
        content_digest: bytes_digest(text.as_bytes()),
        status: TrustedResourceStatus::Trusted,
        grants: None,
    };
    f.service
        .files()
        .trust
        .decide(decision, None)
        .await
        .unwrap();
}

async fn outcome(source: &PermissionSource) -> String {
    match source.prepare(request()).await.unwrap().check() {
        Decision::Policy { supervision, .. } => format!("{:?}", supervision.decision),
        Decision::Blocked(blocked) => format!("blocked:{}", blocked.diagnostics[0].code),
        Decision::Stale => "stale".into(),
    }
}

pub(crate) fn user_file(f: &Fixture, name: &str) -> std::path::PathBuf {
    let path = f.service.files().paths.user_config_dir().join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    path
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

#[tokio::test]
async fn a_user_overlay_edited_by_hand_keeps_the_trusted_version_until_it_is_trusted() {
    let (f, _) = started().await;
    let path = user_file(&f, "permissions.json");
    std::fs::write(&path, overlay("deny")).unwrap();
    trust(
        &f,
        TrustedResourceKind::Permissions,
        &path,
        &overlay("deny"),
    )
    .await;
    let source = source_of(&f);
    assert_eq!(outcome(&source).await, "Deny");

    std::fs::write(&path, overlay("allow")).unwrap();
    let reports = source.reload(Some(std::slice::from_ref(&path))).await;
    assert!(reports[0].previous_version_active);
    assert_eq!(outcome(&source).await, "Deny");

    // Trusting exactly those bytes activates them without another reload.
    trust(
        &f,
        TrustedResourceKind::Permissions,
        &path,
        &overlay("allow"),
    )
    .await;
    source.invalidate();
    assert_eq!(outcome(&source).await, "Allow");
}

#[tokio::test]
async fn after_a_restart_an_untrusted_user_overlay_blocks_until_it_is_trusted() {
    let (f, _) = started().await;
    let path = user_file(&f, "permissions.json");
    std::fs::write(&path, overlay("allow")).unwrap();
    let source = source_of(&f);
    assert_eq!(outcome(&source).await, "blocked:needs-review");
    trust(
        &f,
        TrustedResourceKind::Permissions,
        &path,
        &overlay("allow"),
    )
    .await;
    source.invalidate();
    assert_eq!(outcome(&source).await, "Allow");
}

#[tokio::test]
async fn a_user_rule_set_that_waits_for_review_is_not_selectable() {
    let (f, _) = started().await;
    let path = user_file(&f, "rule-sets/mine.json");
    let text = json!({"schemaVersion": 1, "id": "mine", "name": "Mine", "source": "user",
        "enabled": true, "rules": [{"id": "all", "enabled": true, "priority": 0,
        "enforcement": "overridable", "when": {}, "decision": "allow"}]})
    .to_string();
    std::fs::write(&path, &text).unwrap();
    let source = source_of(&f);
    let mine = "mine".to_owned();
    assert!(!source.selectable_rule_set_ids().await.contains(&mine));
    trust(&f, TrustedResourceKind::PermissionRuleSet, &path, &text).await;
    source.invalidate();
    assert!(source.selectable_rule_set_ids().await.contains(&mine));
}

#[tokio::test]
async fn a_hand_edit_applies_only_after_reload_and_an_invalid_file_keeps_the_loaded_one() {
    let (f, source) = started().await;
    let path = user_file(&f, "permissions.json");
    assert_eq!(outcome(&source).await, "Allow");
    std::fs::write(&path, "broken").unwrap();
    assert_eq!(outcome(&source).await, "Allow", "files are not polled");
    let prepared = source.prepare(request()).await.unwrap();
    let reports = source.reload(Some(std::slice::from_ref(&path))).await;
    assert!(matches!(prepared.check(), Decision::Stale));
    assert!(reports[0].previous_version_active);
    assert_eq!(reports[0].diagnostics[0]["code"], "malformed-json");
    assert_eq!(outcome(&source).await, "Allow");
    std::fs::remove_file(&path).unwrap();
    let reports = source.reload(Some(std::slice::from_ref(&path))).await;
    assert!(reports.iter().all(|report| report.diagnostics.is_empty()));
    assert_eq!(outcome(&source).await, "Allow");

    // A file that is already invalid when first loaded has no version to keep.
    std::fs::write(&path, "broken").unwrap();
    assert!(outcome(&source_of(&f)).await.starts_with("blocked:"));
}

#[test]
fn canonical_digests_ignore_key_order_only() {
    let digest = |value: Value| canonical_digest(&value);
    let target = json!({"account": {"id": "a"}, "shell": "/bin/sh"});
    let reordered = json!({"shell": "/bin/sh", "account": {"id": "a"}});
    assert_eq!(digest(target.clone()), digest(reordered));
    let other = json!({"account": {"id": "b"}, "shell": "/bin/sh"});
    assert_ne!(digest(target), digest(other));
}
