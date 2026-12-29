use super::*;

#[test]
fn empty_text_forgets_and_the_oldest_drafts_go_first() {
    let mut drafts = Drafts::new();
    for i in 0..MAX_DRAFTS as i64 + 2 {
        put(&mut drafts, format!("k{i}"), None, "text", i);
    }
    assert_eq!(drafts.len(), MAX_DRAFTS);
    assert!(!drafts.contains_key("k0") && !drafts.contains_key("k1"));
    put(&mut drafts, "k5".into(), None, "  ", 100);
    assert!(!drafts.contains_key("k5"));
}

#[test]
fn restores_the_newest_closed_draft_of_the_project() {
    let mut drafts = Drafts::new();
    put(&mut drafts, "draft:a".into(), Some("p".into()), "old", 1);
    put(&mut drafts, "draft:b".into(), Some("p".into()), "new", 2);
    put(&mut drafts, "draft:c".into(), Some("q".into()), "other", 3);
    put(&mut drafts, "conversation:x".into(), None, "chat", 4);
    assert_eq!(restorable(&drafts, "p", |_| false).as_deref(), Some("b"));
    assert_eq!(
        restorable(&drafts, "p", |id| id == "b").as_deref(),
        Some("a")
    );
    assert_eq!(restorable(&drafts, "p", |_| true), None);
}

#[gpui::test]
fn an_attachment_joins_the_draft_it_was_for(cx: &mut gpui::TestAppContext) {
    let home = std::env::temp_dir().join(format!("nerve-drafts-{}", std::process::id()));
    cx.update(|cx| {
        LocalStorage::init(&home, cx);
        let target = Target::Conversation("a".into());
        append(&target, "@/images/a.png ", cx);
        assert_eq!(load(&target, cx).as_deref(), Some("@/images/a.png "));
        save(&target, "Look at", cx);
        append(&target, "@/images/b.png ", cx);
        assert_eq!(
            load(&target, cx).as_deref(),
            Some("Look at @/images/b.png ")
        );
    });
}
