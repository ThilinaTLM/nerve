use super::*;

#[test]
fn the_variable_replaces_the_default_unless_it_is_empty_or_wrong() {
    let shown = |variable| {
        let (filter, problem) = filter(variable, "warn");
        (filter.to_string(), problem.is_some())
    };
    assert_eq!(shown(None), ("warn".into(), false));
    assert_eq!(shown(Some(" ")), ("warn".into(), false));
    assert_eq!(
        shown(Some("nerve_app=debug")),
        ("nerve_app=debug".into(), false)
    );
    assert_eq!(shown(Some("nerve_app=loud")), ("warn".into(), true));
}
