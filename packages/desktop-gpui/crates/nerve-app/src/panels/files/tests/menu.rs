use super::*;

fn actions(items: &[MenuItem]) -> Vec<MenuAction> {
    items
        .iter()
        .filter_map(|i| match i {
            MenuItem::Action { action, .. } => Some(*action),
            _ => None,
        })
        .collect()
}

fn shortcuts() -> Shortcuts {
    Shortcuts::for_platform(false)
}

#[test]
fn a_file_offers_the_web_menu_without_new_or_paste() {
    use MenuAction::*;
    let menu = build_menu(
        MenuTarget::Entry {
            is_dir: false,
            symlink: false,
        },
        true,
        &shortcuts(),
    );
    assert_eq!(
        actions(&menu),
        [
            Open,
            Rename,
            Duplicate,
            Cut,
            Copy,
            Mention,
            OpenDefault,
            Reveal,
            CopyPath,
            CopyRelativePath,
            Trash
        ]
    );
}

#[test]
fn a_folder_adds_new_and_paste_when_there_is_something_to_paste() {
    use MenuAction::*;
    let target = MenuTarget::Entry {
        is_dir: true,
        symlink: false,
    };
    let with = actions(&build_menu(target, true, &shortcuts()));
    assert_eq!(&with[..3], [Open, NewFile, NewFolder]);
    assert!(with.contains(&Paste));
    assert!(!actions(&build_menu(target, false, &shortcuts())).contains(&Paste));
}

#[test]
fn a_symlinked_folder_cannot_be_opened_or_extended() {
    let menu = build_menu(
        MenuTarget::Entry {
            is_dir: true,
            symlink: true,
        },
        true,
        &shortcuts(),
    );
    assert!(matches!(
        &menu[0],
        MenuItem::Action {
            action: MenuAction::Open,
            disabled: true,
            ..
        }
    ));
    let acts = actions(&menu);
    assert!(!acts.contains(&MenuAction::NewFile) && !acts.contains(&MenuAction::Paste));
}

#[test]
fn the_root_menu_is_new_paste_native_and_path() {
    use MenuAction::*;
    assert_eq!(
        actions(&build_menu(MenuTarget::Root, true, &shortcuts())),
        [NewFile, NewFolder, Paste, OpenDefault, Reveal, CopyPath]
    );
    assert!(!actions(&build_menu(MenuTarget::Root, false, &shortcuts())).contains(&Paste));
}

#[test]
fn a_selection_menu_counts_items_and_trashes_them() {
    use MenuAction::*;
    let menu = build_menu(MenuTarget::Selection { count: 3 }, true, &shortcuts());
    assert_eq!(menu[0], MenuItem::Header("3 items selected".into()));
    assert_eq!(
        actions(&menu),
        [Cut, Copy, Mention, CopyRelativePath, Trash]
    );
}

#[test]
fn trash_is_destructive_and_shows_the_platform_key() {
    let menu = build_menu(
        MenuTarget::Selection { count: 2 },
        false,
        &Shortcuts::for_platform(true),
    );
    assert!(matches!(
        menu.last(),
        Some(MenuItem::Action {
            destructive: true,
            shortcut: Some("⌘⌫"),
            ..
        })
    ));
}
