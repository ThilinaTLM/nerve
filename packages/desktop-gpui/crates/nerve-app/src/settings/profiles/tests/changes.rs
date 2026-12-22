use serde_json::{Value, json};

use super::*;

fn model() -> Value {
    json!({ "provider": "test", "modelId": "one" })
}

fn base() -> Value {
    json!({
        "instructions": "Plan carefully.",
        "recommendations": {
            "model": model(),
            "reasoningLevel": "low",
            "tools": { "web_search": { "enabled": true } },
        },
        "requirements": { "permissionRuleSetId": "read_only" },
    })
}

fn draft(key: &str, mode: Mode, value: Value) -> Draft {
    Draft {
        key: key.into(),
        mode,
        value,
    }
}

fn applied(definition: &Value, key: &str, mode: Mode, value: Value) -> Value {
    apply(definition, &draft(key, mode, value)).expect("applies")
}

#[test]
fn use_settings_removes_both_contributions_and_nothing_else() {
    let base = base();
    let result = applied(&base, "permission", Mode::Settings, json!("read_only"));
    assert_eq!(result["requirements"], json!({}));
    assert_eq!(result["recommendations"], base["recommendations"]);
    assert_eq!(result["instructions"], base["instructions"]);
}

#[test]
fn the_model_picker_writes_both_settings_with_their_own_modes() {
    let value = json!({
        "model": model(), "thinking": "high",
        "modelMode": "settings", "thinkingMode": "require",
    });
    let result = applied(&base(), "model", Mode::Recommend, value);
    assert_eq!(result["recommendations"].get("model"), None);
    assert_eq!(result["recommendations"].get("reasoningLevel"), None);
    assert_eq!(result["requirements"].get("model"), None);
    assert_eq!(result["requirements"]["reasoningLevel"], "high");
    let row = changes(&result)
        .into_iter()
        .find(|c| c.key == "model")
        .unwrap();
    assert_eq!(row.value["thinkingMode"], "require");
    assert_eq!(row.value["modelMode"], "settings");
}

#[test]
fn a_mode_without_its_value_is_refused() {
    let change = draft(
        "model",
        Mode::Require,
        json!({ "model": model(), "thinkingMode": "require" }),
    );
    assert_eq!(
        apply(&base(), &change),
        Err("Choose a value for reasoningLevel, or use settings.".to_string())
    );
}

#[test]
fn moving_a_tool_removes_the_other_contribution() {
    let result = applied(
        &base(),
        "tool:web_search",
        Mode::Require,
        json!({ "enabled": false }),
    );
    assert_eq!(result["recommendations"]["tools"], json!({}));
    assert_eq!(
        result["requirements"]["tools"]["web_search"],
        json!({ "enabled": false })
    );
    assert_eq!(result["requirements"]["permissionRuleSetId"], "read_only");
}

#[test]
fn a_mixed_tool_shows_once_with_all_its_values() {
    let profile = json!({
        "recommendations": { "tools": { "python_exec": { "enabled": true } } },
        "requirements": { "tools": { "python_exec": { "settings": { "interpreterPath": "/py" } } } },
    });
    let rows = changes(&profile);
    assert_eq!(rows.len(), 1);
    assert!(rows[0].mixed);
    let all = json!({ "enabled": true, "settings": { "interpreterPath": "/py" } });
    assert_eq!(rows[0].value, all);
    let next = applied(&profile, "tool:python_exec", Mode::Recommend, all.clone());
    assert_eq!(next["recommendations"]["tools"]["python_exec"], all);
    assert_eq!(next["requirements"]["tools"], json!({}));
}

#[test]
fn skill_edits_keep_other_skills_and_their_policies() {
    let profile = json!({
        "recommendations": { "skills": { "file": { "test": false } } },
        "requirements": {
            "skills": { "file": { "review": false }, "agentBrowser": { "browser": true } },
        },
    });
    let next = applied(&profile, "skill:file:review", Mode::Settings, json!(false));
    assert_eq!(next["requirements"]["skills"]["file"], json!({}));
    assert_eq!(next["recommendations"]["skills"]["file"]["test"], false);
    assert_eq!(
        next["requirements"]["skills"]["agentBrowser"]["browser"],
        true
    );
    let legacy = json!({
        "recommendations": {
            "skills": { "defaults": { "file": false }, "file": { "review": true } },
        },
    });
    let keys: Vec<String> = changes(&legacy).into_iter().map(|c| c.key).collect();
    assert_eq!(keys, ["skill:file:review"]);
}

#[test]
fn removing_instructions_empties_them() {
    let base = base();
    let next = applied(
        &base,
        "instructions",
        Mode::Settings,
        base["instructions"].clone(),
    );
    assert_eq!(next["instructions"], "");
}

#[test]
fn one_model_policy_covers_the_fields_that_exist() {
    let both = draft(
        "model",
        Mode::Recommend,
        json!({ "model": model(), "thinking": "low",
                "modelMode": "require", "thinkingMode": "recommend" }),
    );
    let required = apply(&base(), &with_mode(&both, Mode::Require)).unwrap();
    assert_eq!(required["requirements"]["reasoningLevel"], "low");
    assert_eq!(required["requirements"]["model"], model());
    let only = draft("model", Mode::Recommend, json!({ "model": model() }));
    let next = apply(&base(), &with_mode(&only, Mode::Recommend)).unwrap();
    assert_eq!(next["recommendations"].get("reasoningLevel"), None);
    let removed = apply(&required, &with_mode(&both, Mode::Settings)).unwrap();
    assert_eq!(removed["requirements"].get("model"), None);
    assert_eq!(removed["requirements"].get("reasoningLevel"), None);
}

#[test]
fn add_leaves_out_what_is_changed_and_flips_the_rest() {
    let changed = changes(&json!({
        "recommendations": { "model": model(), "skills": { "file": { "review": false } } },
    }));
    let candidate = |key: &str, default_on| Candidate {
        key: key.into(),
        label: key.into(),
        default_on,
    };
    let groups = addable(
        &changed,
        vec![
            candidate("tool:bash", None),
            candidate("tool:web_search", Some(true)),
        ],
        vec![
            candidate("skill:file:review", Some(true)),
            candidate("skill:nerve:research", Some(false)),
        ],
    );
    let keys: Vec<(&str, Vec<&str>)> = groups
        .iter()
        .map(|(g, items)| (*g, items.iter().map(|i| i.key.as_str()).collect()))
        .collect();
    assert_eq!(
        keys,
        [
            ("Basics", vec!["permission", "compaction", "instructions"]),
            ("Tools", vec!["tool:bash", "tool:web_search"]),
            ("Skills", vec!["skill:nerve:research"]),
        ]
    );
    assert_eq!(groups[1].1[0].turns_to, None);
    assert_eq!(groups[1].1[1].turns_to, Some(false));
    assert_eq!(groups[2].1[0].turns_to, Some(true));
}

#[test]
fn sections_come_in_a_fixed_order() {
    let mut profile = base();
    profile["recommendations"]["skills"] = json!({ "file": { "review": true } });
    let rows = changes(&profile);
    let got: Vec<(&str, Vec<&str>)> = sections(&rows)
        .into_iter()
        .map(|(label, rows)| (label, rows.iter().map(|c| c.key.as_str()).collect()))
        .collect();
    assert_eq!(
        got,
        [
            ("Basics", vec!["model", "permission", "instructions"]),
            ("Tools", vec!["tool:web_search"]),
            ("Skills", vec!["skill:file:review"]),
        ]
    );
}

#[test]
fn names_are_slugs_that_fit_and_are_free() {
    let taken = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    assert_eq!(
        normalize_name("UI_Developer helper!"),
        "ui-developer-helper"
    );
    assert_eq!(duplicate_name("ui-developer"), "ui-developer-copy");
    assert_eq!(
        duplicate_name(&"a".repeat(32)),
        format!("{}-copy", "a".repeat(27))
    );
    assert_eq!(
        duplicate_name(&format!("{}-long", "a".repeat(26))),
        format!("{}-copy", "a".repeat(26))
    );
    assert_eq!(unique_name("new-profile", &[]), "new-profile");
    assert_eq!(
        unique_name("new-profile", &taken(&["new-profile", "new-profile-2"])),
        "new-profile-3"
    );
    let long = "a".repeat(32);
    assert_eq!(unique_name(&long, std::slice::from_ref(&long)).len(), 32);
    assert_eq!(
        id_from_label("Developer II copy", "x", &[]),
        "developer-ii-copy"
    );
    assert_eq!(
        id_from_label(" -- Fast / Review -- ", "x", &[]),
        "fast-review"
    );
    assert_eq!(
        id_from_label("!!!", "developer-copy", &[]),
        "developer-copy"
    );
    assert_eq!(
        id_from_label("Developer", "x", &taken(&["developer"])),
        "developer-2"
    );
    assert_eq!(id_problem("reviewer", &taken(&["developer"])), None);
    assert!(
        id_problem("developer", &taken(&["developer"]))
            .unwrap()
            .contains("Another profile")
    );
    for bad in ["", "dev-", "-dev", "dev--ops", "Dev", &"a".repeat(33)] {
        assert!(id_problem(bad, &[]).unwrap().contains("lowercase"), "{bad}");
    }
}
