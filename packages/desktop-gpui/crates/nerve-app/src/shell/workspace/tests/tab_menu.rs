use super::*;

fn shortcuts() -> Shortcuts {
    Shortcuts::for_platform(true)
}

fn item<'a>(items: &'a [TabMenuItem], action: TabMenuAction) -> &'a TabMenuItem {
    items
        .iter()
        .find(|entry| matches!(entry, TabMenuItem::Item { action: a, .. } if *a == action))
        .expect("the menu has this action")
}

fn label<'a>(items: &'a [TabMenuItem], action: TabMenuAction) -> &'a str {
    match item(items, action) {
        TabMenuItem::Item { label, .. } => label,
        TabMenuItem::Separator => unreachable!(),
    }
}

fn disabled(items: &[TabMenuItem], action: TabMenuAction) -> bool {
    match item(items, action) {
        TabMenuItem::Item { disabled, .. } => *disabled,
        TabMenuItem::Separator => unreachable!(),
    }
}

fn actions(items: &[TabMenuItem]) -> Vec<TabMenuAction> {
    items
        .iter()
        .filter_map(|entry| match entry {
            TabMenuItem::Item { action, .. } => Some(*action),
            TabMenuItem::Separator => None,
        })
        .collect()
}

fn separators(items: &[TabMenuItem]) -> usize {
    items
        .iter()
        .filter(|entry| matches!(entry, TabMenuItem::Separator))
        .count()
}

#[test]
fn conversation_menu_groups_and_order_match_the_web() {
    let kind = TabMenuKind::Conversation {
        pinned: false,
        done: false,
    };
    let items = menu(&kind, 1, 3, &shortcuts());
    assert_eq!(separators(&items), 3);
    assert_eq!(
        actions(&items),
        [
            TabMenuAction::Rename,
            TabMenuAction::TogglePin,
            TabMenuAction::ToggleDone,
            TabMenuAction::ClosePane,
            TabMenuAction::CloseOthers,
            TabMenuAction::CloseRight,
            TabMenuAction::CloseLeft,
            TabMenuAction::MoveLeft,
            TabMenuAction::MoveRight,
            TabMenuAction::Refresh,
            TabMenuAction::CopyId,
        ]
    );
    assert_eq!(label(&items, TabMenuAction::TogglePin), "Pin");
    assert_eq!(label(&items, TabMenuAction::ToggleDone), "Mark done");
    assert_eq!(
        match item(&items, TabMenuAction::ClosePane) {
            TabMenuItem::Item { shortcut, .. } => *shortcut,
            TabMenuItem::Separator => unreachable!(),
        },
        Some("⌘W")
    );
    assert_eq!(
        match item(&items, TabMenuAction::CloseOthers) {
            TabMenuItem::Item { shortcut, .. } => *shortcut,
            TabMenuItem::Separator => unreachable!(),
        },
        Some("⇧⌘W")
    );
    assert_eq!(
        match item(&items, TabMenuAction::Refresh) {
            TabMenuItem::Item { shortcut, .. } => *shortcut,
            TabMenuItem::Separator => unreachable!(),
        },
        Some("⌘R")
    );
    assert!(items.iter().all(|entry| match entry {
        TabMenuItem::Item { disabled, .. } => !disabled,
        TabMenuItem::Separator => true,
    }));
}

#[test]
fn pinned_and_done_conversations_offer_the_opposite_action() {
    let items = menu(
        &TabMenuKind::Conversation {
            pinned: true,
            done: true,
        },
        0,
        2,
        &shortcuts(),
    );
    assert_eq!(label(&items, TabMenuAction::TogglePin), "Unpin");
    assert_eq!(label(&items, TabMenuAction::ToggleDone), "Reopen");
    assert_eq!(
        match item(&items, TabMenuAction::TogglePin) {
            TabMenuItem::Item { icon, .. } => *icon,
            TabMenuItem::Separator => unreachable!(),
        },
        Some(IconName::PinOff)
    );
    assert_eq!(
        match item(&items, TabMenuAction::ToggleDone) {
            TabMenuItem::Item { icon, .. } => *icon,
            TabMenuItem::Separator => unreachable!(),
        },
        Some(IconName::RotateCcw)
    );
}

#[test]
fn close_and_move_items_disable_at_the_edges() {
    let kind = TabMenuKind::Refreshable;
    let single = menu(&kind, 0, 1, &shortcuts());
    assert!(!disabled(&single, TabMenuAction::ClosePane));
    assert!(disabled(&single, TabMenuAction::CloseOthers));
    assert!(disabled(&single, TabMenuAction::CloseRight));
    assert!(disabled(&single, TabMenuAction::CloseLeft));
    assert!(disabled(&single, TabMenuAction::MoveLeft));
    assert!(disabled(&single, TabMenuAction::MoveRight));

    let first = menu(&kind, 0, 3, &shortcuts());
    assert!(!disabled(&first, TabMenuAction::CloseOthers));
    assert!(!disabled(&first, TabMenuAction::CloseRight));
    assert!(disabled(&first, TabMenuAction::CloseLeft));
    assert!(!disabled(&first, TabMenuAction::MoveRight));
    assert!(disabled(&first, TabMenuAction::MoveLeft));

    let last = menu(&kind, 2, 3, &shortcuts());
    assert!(disabled(&last, TabMenuAction::CloseRight));
    assert!(!disabled(&last, TabMenuAction::CloseLeft));
    assert!(!disabled(&last, TabMenuAction::MoveLeft));
    assert!(disabled(&last, TabMenuAction::MoveRight));
}

#[test]
fn file_menu_offers_file_items_and_respects_paths_and_wrap() {
    let kind = TabMenuKind::File {
        preview: false,
        wrap: false,
        has_relative_path: true,
        has_absolute_path: true,
    };
    let items = menu(&kind, 1, 2, &shortcuts());
    assert_eq!(separators(&items), 3);
    assert_eq!(
        actions(&items),
        [
            TabMenuAction::CopyPath,
            TabMenuAction::CopyRelativePath,
            TabMenuAction::RevealInFiles,
            TabMenuAction::ToggleWrap,
            TabMenuAction::ClosePane,
            TabMenuAction::CloseOthers,
            TabMenuAction::CloseRight,
            TabMenuAction::CloseLeft,
            TabMenuAction::MoveLeft,
            TabMenuAction::MoveRight,
            TabMenuAction::Refresh,
        ]
    );
    assert_eq!(label(&items, TabMenuAction::ToggleWrap), "Wrap long lines");
    assert!(matches!(
        item(&items, TabMenuAction::ToggleWrap),
        TabMenuItem::Item {
            checked: Some(false),
            ..
        }
    ));
    assert!(!disabled(&items, TabMenuAction::Refresh));

    let wrapped = menu(
        &TabMenuKind::File {
            preview: false,
            wrap: true,
            has_relative_path: false,
            has_absolute_path: false,
        },
        0,
        1,
        &shortcuts(),
    );
    assert!(matches!(
        item(&wrapped, TabMenuAction::ToggleWrap),
        TabMenuItem::Item {
            checked: Some(true),
            ..
        }
    ));
    assert!(disabled(&wrapped, TabMenuAction::CopyPath));
    assert!(disabled(&wrapped, TabMenuAction::CopyRelativePath));
    assert!(disabled(&wrapped, TabMenuAction::RevealInFiles));
    assert!(!disabled(&wrapped, TabMenuAction::ToggleWrap));
}

#[test]
fn refresh_is_disabled_for_static_tabs_and_other_kinds_skip_content() {
    let items = menu(&TabMenuKind::Static, 0, 1, &shortcuts());
    assert_eq!(separators(&items), 2);
    assert_eq!(
        actions(&items),
        [
            TabMenuAction::ClosePane,
            TabMenuAction::CloseOthers,
            TabMenuAction::CloseRight,
            TabMenuAction::CloseLeft,
            TabMenuAction::MoveLeft,
            TabMenuAction::MoveRight,
            TabMenuAction::Refresh,
        ]
    );
    assert!(disabled(&items, TabMenuAction::Refresh));

    let refreshable = menu(&TabMenuKind::Refreshable, 0, 1, &shortcuts());
    assert!(!disabled(&refreshable, TabMenuAction::Refresh));
}

#[test]
fn shortcut_labels_follow_the_platform() {
    let mac = Shortcuts::for_platform(true);
    assert_eq!(mac.close, "⌘W");
    assert_eq!(mac.close_others, "⇧⌘W");
    assert_eq!(mac.refresh, "⌘R");
    let other = Shortcuts::for_platform(false);
    assert_eq!(other.close, "Ctrl+W");
    assert_eq!(other.close_others, "Ctrl+Shift+W");
    assert_eq!(other.refresh, "Ctrl+R");
}
