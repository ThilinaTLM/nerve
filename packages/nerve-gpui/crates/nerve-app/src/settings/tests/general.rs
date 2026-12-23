use serde_json::json;

use super::*;

fn stored(overrides: Value) -> Stored {
    Stored {
        overrides,
        start_profile: None,
    }
}

/// A page whose layers chose `user` and `project`.
fn page(user: Value, project: Value) -> Page {
    let user_values = Values::new(&user, None);
    Page {
        defaults: Values::new(&json!({}), None),
        project: Some(ProjectValues {
            values: Values::new(&merge(&user, &project), None),
            stored: stored(project),
            locked: false,
        }),
        user: user_values,
        user_stored: stored(user),
    }
}

fn auto(value: bool) -> Edit {
    Edit::Setting(Field::Auto, value.into())
}

fn summary(writes: &[Write]) -> Vec<(Layer, Value, Vec<String>)> {
    writes
        .iter()
        .map(|w| (w.layer, w.changes.clone(), w.resets.clone()))
        .collect()
}

const AUTO_RESET: &str = "/overrides/compaction/auto";

#[test]
fn a_project_value_set_back_to_the_users_clears_the_override() {
    let page = page(json!({}), json!({ "compaction": { "auto": false } }));
    assert_eq!(
        summary(&page.set(Layer::Project, &auto(true))),
        [(Layer::Project, json!({}), vec![AUTO_RESET.to_string()])]
    );
}

#[test]
fn a_user_change_equal_to_the_projects_clears_the_projects_choice_after_the_users() {
    let page = page(json!({}), json!({ "compaction": { "auto": false } }));
    assert_eq!(
        summary(&page.set(Layer::User, &auto(false))),
        [
            (
                Layer::User,
                json!({ "compaction": { "auto": false } }),
                vec![]
            ),
            (Layer::Project, json!({}), vec![AUTO_RESET.to_string()]),
        ]
    );
}

#[test]
fn resetting_the_user_drops_a_project_choice_that_matches_the_default() {
    let mut page = page(json!({ "compaction": { "auto": false } }), json!({}));
    page.project.as_mut().unwrap().stored = stored(json!({ "compaction": { "auto": true } }));
    page.project.as_mut().unwrap().values = Values::new(&json!({}), None);
    assert_eq!(page.reset(Layer::User, Field::Auto).len(), 2);
}

#[test]
fn a_locked_project_file_is_never_written() {
    let mut page = page(json!({}), json!({ "compaction": { "auto": false } }));
    let project = page.project.as_mut().unwrap();
    project.locked = true;
    project.values = page.user.clone();
    let writes = page.set(Layer::User, &auto(false));
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].layer, Layer::User);
}

#[test]
fn the_model_and_reasoning_level_are_set_and_reset_together() {
    let page = page(json!({ "reasoningLevel": "high" }), json!({}));
    assert_eq!(
        page.reset(Layer::User, Field::Model)[0].resets,
        ["/overrides/model", "/overrides/reasoningLevel"]
    );
}

#[test]
fn the_start_profile_is_written_to_the_conversation_defaults() {
    let page = page(json!({}), json!({}));
    let writes = page.set(Layer::Project, &Edit::StartProfile("planning".into()));
    assert!(writes[0].preference);
    assert_eq!(
        writes[0].changes,
        json!({ "defaultAgentProfile": "planning" })
    );
    // The default profile chosen again writes nothing.
    assert!(
        page.set(
            Layer::User,
            &Edit::StartProfile(DEFAULT_AGENT_PROFILE.into())
        )
        .is_empty()
    );
}

#[test]
fn overrides_equal_to_the_inherited_value_choose_nothing() {
    let inherited = json!({ "compaction": { "auto": true }, "permissionRuleSetId": "autonomous" });
    assert_eq!(
        normalize(
            &json!({ "compaction": { "auto": true }, "permissionRuleSetId": "read_only" }),
            &inherited
        ),
        json!({ "permissionRuleSetId": "read_only" })
    );
}

#[test]
fn another_layers_reasoning_level_is_fitted_and_an_explicit_pair_conflicts() {
    let model = json!({ "model": { "provider": "p", "modelId": "m" } });
    let level = json!({ "reasoningLevel": "max" });
    let mut values = Values::new(&merge(&level, &model), None);
    assert!(!fit_reasoning(
        &mut values,
        &[&level, &model],
        &[ThinkingLevel::Low]
    ));
    assert_eq!(values.reasoning(), ThinkingLevel::Low);
    let pair = merge(&level, &model);
    let mut values = Values::new(&pair, None);
    assert!(fit_reasoning(&mut values, &[&pair], &[ThinkingLevel::Low]));
    assert_eq!(values.reasoning(), ThinkingLevel::Max);
}

#[test]
fn token_limits_are_typed_in_thousands() {
    assert_eq!(parse_token_limit(""), Some(None));
    assert_eq!(parse_token_limit("400"), Some(Some(400_000)));
    assert_eq!(parse_token_limit("19"), None);
    assert_eq!(parse_token_limit("10001"), None);
    assert_eq!(parse_token_limit("1.5"), None);
    assert_eq!(token_limit_text(Some(400_000)), "400k tokens");
    assert_eq!(token_limit_text(None), "No limit");
    assert_eq!(token_limit_input(Some(20_500)), "20.5");
    assert_eq!(parse_percent("7"), None);
    assert_eq!(parse_percent("75"), Some(75));
}
