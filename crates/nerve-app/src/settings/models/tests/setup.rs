use serde_json::{Value, json};

use super::*;
use crate::settings::profiles::{Entry, rows};

fn model(id: &str) -> ModelRef {
    ModelRef {
        provider: "p".into(),
        model_id: id.into(),
    }
}

fn entry(name: &str, usable_by: &str, more: Value) -> Entry {
    let mut definition = json!({ "name": name, "usableBy": usable_by });
    for (key, value) in more.as_object().expect("an object") {
        definition[key] = value.clone();
    }
    serde_json::from_value(json!({
        "name": name, "source": "user", "trustState": "trusted", "definition": definition,
    }))
    .expect("an entry")
}

fn setup(settings: Value, profiles: &[Entry], listed: &[&str]) -> Setup {
    let listed = listed.iter().map(|id| model(id)).collect();
    Setup::new(&settings, &rows(profiles, None, None), listed)
}

fn on(id: &str) -> Value {
    json!({ "model": model(id).to_json() })
}

#[test]
fn model_and_level_follow_the_default_on_their_own() {
    let setup = setup(
        json!({ "model": model("a").to_json(), "reasoningLevel": "medium" }),
        &[
            entry("review", "subagent", json!({})),
            entry(
                "plan",
                "lead",
                json!({ "recommendations": { "reasoningLevel": "high" } }),
            ),
        ],
        &[],
    );
    let keys: Vec<&str> = setup.uses.iter().map(|u| u.key.as_str()).collect();
    assert_eq!(keys, [DEFAULT, "plan", "review"]);
    let plan = setup.find("plan").expect("listed");
    assert_eq!(setup.model(plan), Some(model("a")));
    assert_eq!(setup.level(plan), ThinkingLevel::High);
    let review = setup.find("review").expect("listed");
    assert_eq!(setup.level(review), ThinkingLevel::Medium);
    // The default is the only use the page shows with the model.
    assert_eq!(setup.users(&model("a")).len(), 1);
}

#[test]
fn a_launch_setting_beats_a_recommendation_but_not_a_requirement() {
    let settings = json!({ "subagents": { "soft": on("launch"), "hard": on("launch") } });
    let setup = setup(
        settings,
        &[
            entry("soft", "subagent", json!({ "recommendations": on("own") })),
            entry("hard", "subagent", json!({ "requirements": on("own") })),
        ],
        &[],
    );
    assert_eq!(setup.find("soft").unwrap().model, Some(model("launch")));
    assert_eq!(setup.find("hard").unwrap().model, Some(model("own")));
}

#[test]
fn rows_are_sorted_by_provider_then_name() {
    let setup = setup(
        on("z-default"),
        &[
            entry("a", "subagent", json!({ "recommendations": on("gone") })),
            entry(
                "b",
                "subagent",
                json!({ "recommendations": on("unlisted") }),
            ),
        ],
        &["z-default", "spare", "other"],
    );
    let unlisted = setup.unlisted(|m| m.model_id != "gone");
    assert_eq!(unlisted, [model("unlisted")]);
    // By the shown names, whatever their case, and not by use.
    let names = |m: &ModelRef| match m.model_id.as_str() {
        "other" => ("alpha".into(), "Zeta".into()),
        "spare" => ("Beta".into(), "apple".into()),
        id => ("Beta".into(), id.to_uppercase()),
    };
    assert_eq!(
        setup.rows(names, &unlisted),
        ["other", "spare", "gone", "z-default"].map(model)
    );
}

#[test]
fn an_empty_list_misses_nothing_and_shows_what_is_used() {
    let setup = setup(on("a"), &[], &[]);
    assert!(setup.unlisted(|_| true).is_empty());
    assert_eq!(
        setup.rows(|m| (m.provider.clone(), m.model_id.clone()), &[]),
        [model("a")]
    );
}

#[test]
fn replacing_in_the_list_keeps_the_place_and_never_doubles() {
    let replace = ListChange::Replace(model("old"), model("new"));
    assert_eq!(
        change_list(&["old", "b"].map(model), &replace),
        Some(["new", "b"].map(model).to_vec())
    );
    assert_eq!(
        change_list(&["old", "new"].map(model), &replace),
        Some(vec![model("new")])
    );
    let add = ListChange::Add(vec![model("b")]);
    assert_eq!(change_list(&[model("b")], &add), None);
}

#[test]
fn a_profile_keeps_what_it_requires() {
    let definition = json!({
        "requirements": on("old"),
        "recommendations": { "reasoningLevel": "low", "permissionRuleSetId": "read_only" },
    });
    let choice = Choice::Model {
        model: model("new"),
        level: Some(ThinkingLevel::High),
    };
    let next = change_profile(&definition, &choice).expect("applies");
    assert_eq!(next["requirements"], on("new"));
    assert_eq!(
        next["recommendations"],
        json!({ "reasoningLevel": "high", "permissionRuleSetId": "read_only" })
    );
}

#[test]
fn a_level_alone_leaves_the_model_following() {
    let next = change_profile(&json!({}), &Choice::Level(ThinkingLevel::Low)).expect("applies");
    assert_eq!(
        next,
        json!({ "recommendations": { "reasoningLevel": "low" } })
    );
    let back = change_profile(&next, &Choice::Follow).expect("applies");
    assert_eq!(back, json!({ "recommendations": {} }));
}
