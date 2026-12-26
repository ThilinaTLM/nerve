use super::*;

fn value(user: Option<bool>, project: Option<bool>) -> Layered<bool> {
    Layered {
        builtin_default: true,
        user,
        project,
    }
}

fn choices(user: Option<bool>, project: Option<bool>) -> LayerChoices<bool> {
    LayerChoices { user, project }
}

#[test]
fn effective_values_follow_project_then_user_then_the_built_in_default() {
    assert!(*effective(&value(None, None)));
    assert!(!*effective(&value(Some(false), None)));
    assert!(*effective(&value(Some(false), Some(true))));
    assert!(!*user_effective(&value(Some(false), Some(true))));
}

#[test]
fn flipping_the_project_switch_to_the_users_value_clears_the_project_override() {
    let base = value(Some(false), None);
    assert_eq!(
        set_layer(&base, Layer::Project, true),
        choices(Some(false), Some(true))
    );
    assert_eq!(
        set_layer(&value(Some(false), Some(true)), Layer::Project, false),
        choices(Some(false), None)
    );
    // With no user choice the user's value is the built-in default.
    assert_eq!(
        set_layer(&value(None, None), Layer::Project, true),
        choices(None, None)
    );
}

#[test]
fn a_user_change_that_equals_the_project_value_clears_the_project_override() {
    assert_eq!(
        set_layer(&value(Some(false), Some(true)), Layer::User, true),
        choices(None, None)
    );
    // A user change that differs keeps the project override.
    assert_eq!(
        set_layer(&value(None, Some(false)), Layer::User, false),
        choices(Some(false), None)
    );
    assert_eq!(
        set_layer(&value(None, Some(true)), Layer::User, false),
        choices(Some(false), Some(true))
    );
}

#[test]
fn clearing_the_user_choice_drops_a_project_choice_that_now_matches_the_default() {
    assert_eq!(
        clear_layer(&value(Some(false), Some(true)), Layer::User),
        choices(None, None)
    );
    assert_eq!(
        clear_layer(&value(Some(true), Some(false)), Layer::User),
        choices(None, Some(false))
    );
    assert_eq!(
        clear_layer(&value(Some(false), Some(true)), Layer::Project),
        choices(Some(false), None)
    );
}

#[test]
fn equality_compares_structured_values() {
    let value = Layered {
        builtin_default: vec![1],
        user: Some(vec![2]),
        project: None,
    };
    assert_eq!(
        set_layer(&value, Layer::Project, vec![2]),
        LayerChoices {
            user: Some(vec![2]),
            project: None
        }
    );
}

fn writes(value: &Layered<bool>, layer: Layer, next: Option<bool>) -> Vec<(Layer, Option<bool>)> {
    let mut out = Vec::new();
    apply_layer_change(value, layer, next, |layer, value| out.push((layer, value)));
    out
}

#[test]
fn a_project_switch_flipped_back_to_the_users_value_clears_only_the_project_choice() {
    assert_eq!(
        writes(&value(Some(false), Some(true)), Layer::Project, Some(false)),
        [(Layer::Project, None)]
    );
}

#[test]
fn a_user_change_that_makes_user_equal_the_project_clears_both_in_order() {
    assert_eq!(
        writes(&value(Some(false), Some(true)), Layer::User, Some(true)),
        [(Layer::User, None), (Layer::Project, None)]
    );
}

#[test]
fn a_value_that_changes_nothing_writes_nothing() {
    assert!(writes(&value(None, None), Layer::User, Some(true)).is_empty());
}
