use super::*;

#[test]
fn views_are_per_tab_and_flat() {
    let mut views = AgentViews::default();
    assert_eq!(views.show("lead", "a"), None);
    // A grandchild replaces the child; Back goes straight to the lead.
    assert_eq!(views.show("lead", "b").as_deref(), Some("a"));
    assert_eq!(views.viewed("lead"), Some("b"));
    assert_eq!(views.viewed("other"), None);
    assert!(views.is_viewed("b") && !views.is_viewed("a"));
    assert_eq!(views.back("lead").as_deref(), Some("b"));
    assert_eq!(views.viewed("lead"), None);
}

#[test]
fn showing_the_lead_or_the_same_agent_is_a_no_op_or_back() {
    let mut views = AgentViews::default();
    views.show("lead", "a");
    assert_eq!(views.show("lead", "a"), None);
    assert_eq!(views.show("lead", "lead").as_deref(), Some("a"));
    assert_eq!(views.viewed("lead"), None);
}

#[test]
fn root_follows_parents_and_survives_cycles() {
    let parent = |id: &str| match id {
        "c" => Some("b".to_string()),
        "b" => Some("a".to_string()),
        _ => None,
    };
    assert_eq!(root_of("c", parent), "a");
    assert_eq!(root_of("a", parent), "a");
    let cycle = |id: &str| Some(if id == "x" { "y" } else { "x" }.to_string());
    let _ = root_of("x", cycle);
}

#[test]
fn sub_agent_composer_keeps_everything_but_the_prompt() {
    let child = ComposerControls::of(true, true);
    assert!(!child.editor && !child.send && !child.suggestions);
    assert!(child.stop && child.model && child.permission);
    let lead = ComposerControls::of(false, true);
    assert!(lead.editor && lead.send && lead.suggestions);
    assert!(!ComposerControls::of(false, false).editor);
}
