use super::*;

fn conversation(id: &str) -> TabKey {
    TabKey::Conversation(id.into())
}

fn tab(key: TabKey) -> Page {
    Page::Tab("p".into(), key)
}

#[test]
fn opening_a_page_that_is_below_goes_back_to_it() {
    let mut nav = Nav::default();
    let work = Page::Work("p".into(), Work::Changes);
    nav.open(tab(conversation("a")));
    nav.open(work.clone());
    nav.open(tab(TabKey::File("f".into())));
    nav.open(tab(conversation("a")));
    assert_eq!(nav.depth(), 1);
    nav.open(work);
    assert_eq!(nav.back(), Some(Page::Work("p".into(), Work::Changes)));
    assert_eq!(nav.top(), Some(&tab(conversation("a"))));
}

#[test]
fn a_sent_draft_becomes_its_conversation() {
    let mut nav = Nav::default();
    nav.open(Page::Project("p".into()));
    nav.open(tab(TabKey::Draft("d".into())));
    let new = conversation("new");
    assert!(nav.sync_tabs("p", |key| *key == new, Some(&new)));
    assert_eq!(nav.top(), Some(&tab(new)));
    assert_eq!(nav.depth(), 2);
}

#[test]
fn pages_of_closed_tabs_go_and_other_projects_stay() {
    let mut nav = Nav::default();
    nav.open(Page::Tab("other".into(), conversation("x")));
    nav.open(tab(conversation("deleted")));
    let left = conversation("left");
    // Closing activates a neighbour, which was not asked for here.
    assert!(nav.sync_tabs("p", |key| *key == left, Some(&left)));
    assert_eq!(
        nav.top(),
        Some(&Page::Tab("other".into(), conversation("x")))
    );
    assert!(nav.retain_projects(|id| id != "other"));
    assert_eq!(nav.depth(), 0);
}
