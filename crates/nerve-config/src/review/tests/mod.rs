use std::sync::Arc;

use super::*;
use crate::agent::testing::fixture;
use crate::permissions::tests::Engine;

struct Nothing;

#[async_trait]
impl Decided for Nothing {
    async fn decided(&self, _: &ReviewTarget, _: Option<&Path>) -> Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn a_decision_applies_to_the_reviewed_bytes_and_marks_what_is_new() {
    let f = fixture().await;
    let review = ReviewService::new(
        f.service.clone(),
        Arc::new(Engine),
        Arc::new(Nothing),
        Vec::new(),
    );
    let path = f.project.join(".nerve/config/permissions.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = |command: &str| {
        let rule = |id: &str, priority: u64, when: Value| {
            json!({"id": id, "enabled": true, "priority": priority, "enforcement": "overridable",
                "when": when, "decision": "allow"})
        };
        let exact = json!({"operator": "equals", "value": command});
        json!({"version": 4, "schemaVersion": 2, "overlays": [{"ruleSetId": "autonomous",
        "rules": [
            rule("one", 0, json!({"toolNames": ["bash"], "primaryArgument": exact})),
            rule("all", 1, json!({})),
        ]}]})
        .to_string()
    };
    std::fs::write(&path, file("make")).unwrap();
    let target = ReviewTarget {
        kind: "permission-overlay".into(),
        project_id: Some("p".into()),
        id: "permissions.json".into(),
    };
    let first = review.review(&target).await.unwrap();
    assert_eq!(first["state"], "needs_review", "{first}");
    assert_eq!(
        first["items"][0]["text"],
        "Allows every call without asking"
    );
    assert_eq!(first["items"][0]["broad"], true);
    assert_eq!(first["items"][1]["text"], "Allows `make` without asking");
    assert_eq!(first["items"][1]["short"], "Allows make");

    assert!(review.decide(&target, "sha256:00", true).await.is_err());
    let digest = first["digest"].as_str().unwrap();
    let trusted = review.decide(&target, digest, true).await.unwrap();
    assert_eq!(trusted["state"], "trusted");

    std::fs::write(&path, file("make test")).unwrap();
    let changed = review.review(&target).await.unwrap();
    assert_eq!(changed["changedSinceDecision"], true);
    assert_eq!(changed["items"][0]["new"], false);
    assert_eq!(changed["items"][1]["new"], true);
}

fn rule(decision: &str, when: Value) -> Value {
    json!({"id": "r", "enabled": true, "priority": 0, "enforcement": "overridable",
        "when": when, "decision": decision})
}

fn rule_set(rules: &[Value]) -> Value {
    json!({"schemaVersion": 1, "id": "mine", "name": "Mine", "source": "user",
        "enabled": true, "rules": rules})
}

fn broad(lines: &[Line]) -> Vec<&str> {
    lines
        .iter()
        .filter(|line| line.broad)
        .map(|line| line.text.as_str())
        .collect()
}

fn texts(lines: &[Line]) -> Vec<&str> {
    lines.iter().map(|line| line.text.as_str()).collect()
}

#[test]
fn an_allow_with_no_condition_any_command_nerve_folders_or_outside_changes_is_broad() {
    let lines = permissions::rule_set_lines(&rule_set(&[
        rule("allow", json!({})),
        rule("allow", json!({"toolNames": ["bash"]})),
        rule(
            "allow",
            json!({"toolNames": ["write"],
                "primaryTarget": {"root": "nerve_home", "access": "write"}}),
        ),
        rule("allow", json!({"baseRisks": ["external_write"]})),
    ]));
    let mut found = broad(&lines);
    found.sort_unstable();
    assert_eq!(
        found,
        [
            "Allows any shell command without asking",
            "Allows changes to outside services without asking",
            "Allows changes to the Nerve home folder without asking",
            "Allows every call without asking",
        ]
    );
    for entry in &lines {
        assert!(entry.short.encode_utf16().count() <= 32, "{}", entry.short);
    }
}

#[test]
fn a_command_or_pattern_is_not_broad_but_a_leading_wildcard_is() {
    let bash = |operator: &str, value: &str| {
        json!({"toolNames": ["bash"],
            "primaryArgument": {"operator": operator, "value": value}})
    };
    let lines = permissions::rule_set_lines(&rule_set(&[
        rule("allow", bash("equals", "pnpm test")),
        rule("allow", bash("glob", "scripts/*")),
        rule("allow", bash("glob", "*")),
        rule("prompt", bash("equals", "git push")),
        rule("deny", json!({})),
    ]));
    assert_eq!(
        broad(&lines),
        ["Allows commands matching `*` without asking"]
    );
    let found = texts(&lines);
    for expected in [
        "Allows `pnpm test` without asking",
        "Asks before `git push`",
        "Refuses everything else",
    ] {
        assert!(found.contains(&expected), "{found:?}");
    }
    assert_eq!(lines[0].short, "Allows commands matching *");
}

#[test]
fn disabled_rules_and_long_files_are_cut_down_broad_rules_first() {
    let mut rules: Vec<Value> = (0..20)
        .map(|n| rule("allow", json!({"toolNames": [format!("tool-{n}")]})))
        .collect();
    let mut disabled = rule("allow", json!({}));
    disabled["enabled"] = false.into();
    rules.push(disabled);
    rules.push(rule("allow", json!({"toolNames": ["bash"]})));
    let lines = permissions::rule_set_lines(&rule_set(&rules));
    assert!(lines[0].broad);
    assert_eq!(lines.len(), 13);
    assert_eq!(lines[12].text, "And 9 more rules");
    assert!(
        !lines
            .iter()
            .any(|line| line.text.starts_with("Allows every call"))
    );
}

#[test]
fn an_overlay_names_its_rule_set_only_when_there_are_several() {
    let bash = json!({"ruleSetId": "supervised",
        "rules": [rule("allow", json!({"toolNames": ["bash"]}))]});
    let write = json!({"ruleSetId": "autonomous",
        "rules": [rule("prompt", json!({"toolNames": ["write"]}))]});
    let single = permissions::overlay_lines(&json!({"overlays": [bash]}));
    assert_eq!(single[0].text, "Allows any shell command without asking");
    let several = permissions::overlay_lines(&json!({"overlays": [bash, write]}));
    assert!(
        texts(&several)
            .iter()
            .any(|text| text.ends_with("while `supervised` is selected"))
    );
}

fn known_rule_sets(id: &str) -> Option<Value> {
    let decision = match id {
        "autonomous" => "allow",
        "supervised" => "prompt",
        _ => return None,
    };
    Some(rule_set(&[rule(decision, json!({}))]))
}

#[test]
fn a_profile_that_acts_without_asking_or_delegates_is_broad() {
    let profile = json!({
        "name": "reviewer", "usableBy": "both", "instructions": "a\nb\nc",
        "requirements": {"permissionRuleSetId": "autonomous",
            "tools": {"subagents": {"enabled": true}}},
        "recommendations": {"permissionRuleSetId": "supervised"},
    });
    let lines = agent::profile_lines(&profile, false, &known_rule_sets);
    assert_eq!(
        broad(&lines),
        [
            "Runs without asking: requires the `autonomous` rule set",
            "Turns on delegation to sub-agents",
        ]
    );
    assert_eq!(lines[0].short, "Runs without asking");
    let found = texts(&lines);
    assert!(found.contains(&"Recommends the `supervised` rule set"));
    assert!(found.contains(&"3 lines of instructions"));
    assert!(found.iter().any(|text| {
        text.starts_with("Selectable as the main agent and offered as a sub-agent in every project")
    }));
    for entry in &lines {
        assert!(entry.short.encode_utf16().count() <= 32, "{}", entry.short);
    }
}

#[test]
fn a_profile_with_no_risky_setting_has_no_broad_item() {
    let profile = json!({
        "name": "docs", "usableBy": "subagent", "enabled": false, "instructions": "",
        "requirements": {"permissionRuleSetId": "supervised",
            "model": {"provider": "p", "modelId": "m1"}, "reasoningLevel": "low"},
    });
    let lines = agent::profile_lines(&profile, true, &known_rule_sets);
    assert!(broad(&lines).is_empty());
    let found = texts(&lines);
    assert!(found.contains(&"Uses `m1`, thinking low"), "{found:?}");
    assert!(
        found
            .iter()
            .any(|text| text.starts_with("Not offered as a sub-agent"))
    );
}

#[test]
fn preferences_are_broad_for_an_acting_rule_set_or_autonomous_sub_agent() {
    let preferences = json!({"overrides": {
        "permissionRuleSetId": "autonomous",
        "subagents": {"reviewer": {"enabled": true}, "docs": {"enabled": true}},
    }});
    let sub_agent = |name: &str| {
        Some(match name {
            "reviewer" => "autonomous".to_owned(),
            _ => "supervised".to_owned(),
        })
    };
    let lines = agent::preference_lines(&preferences, &known_rule_sets, &sub_agent);
    assert_eq!(
        broad(&lines),
        [
            "Runs without asking: uses the `autonomous` rule set",
            "Turns on the sub-agent `reviewer`, which runs without asking",
        ]
    );
    assert!(texts(&lines).contains(&"Turns on the sub-agent `docs`"));
}

#[test]
fn a_skill_with_a_script_is_broad_and_other_files_are_counted() {
    let file = |path: &str, script: bool| crate::skills::digest::SkillFile {
        path: path.into(),
        bytes: 1,
        script,
    };
    let files = [
        file("SKILL.md", false),
        file("template.md", false),
        file("scripts/collect.sh", true),
    ];
    let lines = skill_lines("Draft release notes", true, &files);
    assert_eq!(broad(&lines), ["May run a script: `scripts/collect.sh`"]);
    assert_eq!(lines[0].short, "May run a script");
    assert_eq!(
        texts(&lines)[1..],
        [
            "Offered to agents in this project as “Draft release notes”",
            "Reads a file that comes with it",
        ]
    );
}

#[test]
fn items_are_broad_first_and_new_only_against_a_snapshot() {
    let lines = [
        line("b", false, None),
        line("a", true, None),
        line("c", false, None),
    ];
    let shape = |approved: Option<&[String]>| -> Vec<(String, bool)> {
        lines::to_items(&lines, approved)
            .iter()
            .map(|item| {
                (
                    item["text"].as_str().unwrap().to_owned(),
                    item["new"].as_bool().unwrap(),
                )
            })
            .collect()
    };
    let approved = ["b".to_owned(), "a".to_owned()];
    let expected = [("a", false), ("b", false), ("c", true)];
    let expected: Vec<(String, bool)> = expected.map(|(t, n)| (t.to_owned(), n)).into();
    assert_eq!(shape(Some(&approved)), expected);
    assert!(shape(None).iter().all(|(_, new)| !new));
}

fn service(f: &crate::agent::testing::Fixture) -> ReviewService {
    ReviewService::new(
        f.service.clone(),
        Arc::new(Engine),
        Arc::new(Nothing),
        Vec::new(),
    )
}

fn target(kind: &str, project: Option<&str>, id: &str) -> ReviewTarget {
    ReviewTarget {
        kind: kind.into(),
        project_id: project.map(str::to_owned),
        id: id.into(),
    }
}

fn exact(command: &str) -> Value {
    let mut entry = rule(
        "allow",
        json!({"toolNames": ["bash"],
            "primaryArgument": {"operator": "equals", "value": command}}),
    );
    entry["id"] = "test".into();
    entry["priority"] = 1.into();
    entry
}

#[tokio::test]
async fn a_user_rule_set_is_reviewed_decided_and_declines_stay() {
    let f = fixture().await;
    let review = service(&f);
    let home = f.service.files().paths.home.clone();
    let path = home.join("config/rule-sets/mine.json");
    let write = |rules: &[Value]| crate::agent::testing::put(&path, &rule_set(rules));
    let mine = target("rule-set", None, "mine");
    let missing = review.review(&mine).await.unwrap_err().to_string();
    assert!(
        missing.contains("There is no permission rule set \"mine\""),
        "{missing}"
    );

    write(&[exact("pnpm test")]);
    let first = review.review(&mine).await.unwrap();
    assert_eq!(first["state"], "needs_review");
    assert_eq!(first["kindLabel"], "Permission rule set");
    assert_eq!(first["changedSinceDecision"], false);
    assert_eq!(first["sources"].as_array().unwrap().len(), 1);
    assert!(first["sources"][0]["bytes"].as_u64().unwrap() > 0);
    assert!(first["changedAt"].is_string());
    let digest = first["digest"].as_str().unwrap().to_owned();
    let trusted = review.decide(&mine, &digest, true).await.unwrap();
    assert_eq!(trusted["state"], "trusted");
    let trust = &f.service.files().trust;
    let key = path.to_string_lossy();
    let row = trust
        .find(TrustedResourceKind::PermissionRuleSet, None, &key)
        .unwrap()
        .unwrap();
    assert_eq!(row.status, nerve_contracts::TrustedResourceStatus::Trusted);
    assert_eq!(
        serde_json::to_value(&row.grants).unwrap(),
        json!({"items": ["Allows `pnpm test` without asking"]})
    );

    // Changed outside Nerve: needs review again, and only the added broad rule is new.
    write(&[exact("pnpm test"), rule("allow", json!({}))]);
    let changed = review.review(&mine).await.unwrap();
    assert_eq!(changed["state"], "needs_review");
    assert_eq!(changed["changedSinceDecision"], true);
    let items: Vec<Value> = changed["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| json!([item["short"], item["broad"], item["new"]]))
        .collect();
    assert_eq!(
        json!(items),
        json!([
            ["Allows every call", true, true],
            ["Allows pnpm test", false, false]
        ])
    );

    // A stale digest records nothing.
    let refused = review.decide(&mine, &digest, false).await.unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("changed since you reviewed it")
    );
    let kept = trust
        .find(TrustedResourceKind::PermissionRuleSet, None, &key)
        .unwrap()
        .unwrap();
    assert_eq!(kept.status, nerve_contracts::TrustedResourceStatus::Trusted);

    // A decline stays whatever the content becomes.
    let digest = changed["digest"].as_str().unwrap();
    let declined = review.decide(&mine, digest, false).await.unwrap();
    assert_eq!(declined["state"], "declined");
    write(&[exact("make")]);
    assert_eq!(review.review(&mine).await.unwrap()["state"], "declined");
}

#[tokio::test]
async fn a_skill_review_lists_every_file_and_digests_the_folder() {
    let f = fixture().await;
    let review = service(&f);
    let folder = f.service.files().paths.home.join("agent/skills/notes");
    std::fs::create_dir_all(folder.join("scripts")).unwrap();
    std::fs::write(
        folder.join("SKILL.md"),
        "---\nname: notes\ndescription: Notes\n---\n",
    )
    .unwrap();
    std::fs::write(folder.join("scripts/run.sh"), "echo hi\n").unwrap();
    let notes = target("skill", None, "notes");
    let first = review.review(&notes).await.unwrap();
    let sources: Vec<Value> = first["sources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|source| json!([source["label"], source["script"] == true]))
        .collect();
    assert_eq!(
        json!(sources),
        json!([["SKILL.md", false], ["scripts/run.sh", true]])
    );
    assert_eq!(first["items"][0]["broad"], true);
    let digest = first["digest"].as_str().unwrap();
    assert!(digest.starts_with("sha256:"));
    review.decide(&notes, digest, true).await.unwrap();
    assert_eq!(review.review(&notes).await.unwrap()["state"], "trusted");
    std::fs::write(folder.join("scripts/run.sh"), "echo changed\n").unwrap();
    assert_eq!(
        review.review(&notes).await.unwrap()["state"],
        "needs_review"
    );
}

#[tokio::test]
async fn some_things_cannot_be_reviewed() {
    let f = fixture().await;
    let review = service(&f);
    let refused = async |target: ReviewTarget, message: &str| {
        let error = review.review(&target).await.unwrap_err().to_string();
        assert!(error.contains(message), "{error}");
    };
    refused(
        target("launch-catalog", None, "launch.json"),
        "not something that needs your approval",
    )
    .await;
    refused(
        target("permission-overlay", Some(""), "permissions.json"),
        "needs the project",
    )
    .await;
    let path = f
        .service
        .files()
        .paths
        .home
        .join("config/rule-sets/mine.json");
    crate::agent::testing::put(&path, &json!("{ nope"));
    refused(
        target("rule-set", None, "mine"),
        "has problems and cannot be reviewed",
    )
    .await;
}
