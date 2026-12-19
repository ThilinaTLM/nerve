use super::*;

fn draft(id: &str) -> DraftTab {
    DraftTab {
        id: id.into(),
        project_id: "p".into(),
        profile: None,
        has_text: false,
    }
}

fn conv(id: &str) -> TabKey {
    TabKey::Conversation(id.into())
}

fn dr(id: &str) -> TabKey {
    TabKey::Draft(id.into())
}

fn keys(tabs: &Tabs) -> Vec<TabKey> {
    tabs.items().iter().map(Tab::key).collect()
}

#[test]
fn several_drafts_open_side_by_side() {
    let mut tabs = Tabs::default();
    tabs.open_draft(draft("a"));
    tabs.open_conversation("c1");
    tabs.open_draft(draft("b"));
    assert_eq!(keys(&tabs), [dr("a"), conv("c1"), dr("b")]);
    assert_eq!(tabs.active(), Some(&dr("b")));
    assert_eq!(tabs.active_draft().map(|d| d.id.as_str()), Some("b"));
    assert_eq!(tabs.active_conversation(), None);
}

#[test]
fn promote_replaces_the_draft_in_place() {
    let mut tabs = Tabs::default();
    tabs.open_conversation("c1");
    tabs.open_draft(draft("a"));
    tabs.open_conversation("c2");
    tabs.activate(&dr("a"));
    tabs.promote("a", "c3");
    assert_eq!(keys(&tabs), [conv("c1"), conv("c3"), conv("c2")]);
    assert_eq!(tabs.active(), Some(&conv("c3")));
}

#[test]
fn promoting_a_background_draft_keeps_the_active_tab() {
    let mut tabs = Tabs::default();
    tabs.open_draft(draft("a"));
    tabs.open_conversation("c1");
    tabs.promote("a", "c2");
    assert_eq!(keys(&tabs), [conv("c2"), conv("c1")]);
    assert_eq!(tabs.active(), Some(&conv("c1")));
}

#[test]
fn closing_selects_the_right_neighbour_across_kinds_else_the_left() {
    let mut tabs = Tabs::default();
    tabs.open_conversation("c1");
    tabs.open_draft(draft("a"));
    tabs.open_conversation("c2");
    tabs.activate(&conv("c1"));
    tabs.close(&conv("c1"));
    assert_eq!(tabs.active(), Some(&dr("a")));
    tabs.activate(&conv("c2"));
    tabs.close(&conv("c2"));
    assert_eq!(tabs.active(), Some(&dr("a")));
    tabs.close(&dr("a"));
    assert_eq!(tabs.active(), None);
    assert!(tabs.items().is_empty());
}

#[test]
fn closing_a_background_tab_keeps_the_active_one() {
    let mut tabs = Tabs::default();
    tabs.open_draft(draft("a"));
    tabs.open_draft(draft("b"));
    tabs.close(&dr("a"));
    assert_eq!(tabs.active(), Some(&dr("b")));
}

#[test]
fn drafts_reorder_like_conversations() {
    let mut tabs = Tabs::default();
    tabs.open_conversation("c1");
    tabs.open_draft(draft("a"));
    tabs.open_conversation("c2");
    tabs.move_tab(&dr("a"), 3);
    assert_eq!(keys(&tabs), [conv("c1"), conv("c2"), dr("a")]);
    tabs.move_tab(&dr("a"), 0);
    assert_eq!(keys(&tabs), [dr("a"), conv("c1"), conv("c2")]);
}
