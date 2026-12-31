use super::*;
use crate::shell::workspace::phone::Work;

fn shown(page: Option<Page>, root: Root, depth: usize) -> Shown {
    Shown { page, root, depth }
}

fn kind(from: &Shown, to: &Shown) -> Option<TurnKind> {
    Turn::new(from.clone(), to).map(|turn| turn.kind)
}

#[test]
fn a_page_turns_the_way_the_user_goes() {
    let inbox = shown(None, Root::Inbox, 0);
    let projects = shown(None, Root::Projects, 0);
    let project = shown(Some(Page::Project("p".into())), Root::Projects, 1);
    let work = |part| shown(Some(Page::Work("p".into(), part)), Root::Projects, 2);
    assert_eq!(kind(&projects, &project), Some(TurnKind::Forward));
    assert_eq!(kind(&project, &projects), Some(TurnKind::Back));
    assert_eq!(kind(&inbox, &projects), Some(TurnKind::Swap));
    assert_eq!(
        kind(&work(Work::Files), &work(Work::Notes)),
        Some(TurnKind::Swap)
    );
}

#[test]
fn a_sent_draft_does_not_turn_the_page() {
    let tab = |key| shown(Some(Page::Tab("p".into(), key)), Root::Inbox, 1);
    let draft = tab(TabKey::Draft("d".into()));
    assert_eq!(kind(&draft, &tab(TabKey::Conversation("c".into()))), None);
}

#[test]
fn the_clock_starts_with_the_first_frame_and_ends() {
    let mut turn = Turn::new(
        shown(None, Root::Inbox, 0),
        &shown(Some(Page::Status), Root::Inbox, 1),
    )
    .unwrap();
    let start = Instant::now();
    assert_eq!(turn.step(start), Some((TurnKind::Forward, 0.)));
    let half = turn.step(start + PAGE_TURN / 2).unwrap().1;
    assert!(half > 0.5 && half < 1.);
    assert_eq!(turn.step(start + PAGE_TURN), None);
}
