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
        None,
        &shortcuts(),
        Default::default(),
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
    let with = actions(&build_menu(
        target,
        true,
        None,
        &shortcuts(),
        Default::default(),
    ));
    assert_eq!(&with[..3], [Open, NewFile, NewFolder]);
    assert!(with.contains(&Paste));
    assert!(
        !actions(&build_menu(
            target,
            false,
            None,
            &shortcuts(),
            Default::default()
        ))
        .contains(&Paste)
    );
}

#[test]
fn a_symlinked_folder_cannot_be_opened_or_extended() {
    let menu = build_menu(
        MenuTarget::Entry {
            is_dir: true,
            symlink: true,
        },
        true,
        None,
        &shortcuts(),
        Default::default(),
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
        actions(&build_menu(
            MenuTarget::Root,
            true,
            None,
            &shortcuts(),
            Default::default()
        )),
        [NewFile, NewFolder, Paste, OpenDefault, Reveal, CopyPath]
    );
    assert!(
        !actions(&build_menu(
            MenuTarget::Root,
            false,
            None,
            &shortcuts(),
            Default::default()
        ))
        .contains(&Paste)
    );
}

#[test]
fn a_selection_menu_counts_items_and_trashes_them() {
    use MenuAction::*;
    let menu = build_menu(
        MenuTarget::Selection { count: 3 },
        true,
        None,
        &shortcuts(),
        Default::default(),
    );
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
        None,
        &Shortcuts::for_platform(true),
        Default::default(),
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

#[test]
fn undo_shows_in_every_menu_with_what_it_reverses() {
    for target in [
        MenuTarget::Root,
        MenuTarget::Entry {
            is_dir: false,
            symlink: false,
        },
        MenuTarget::Selection { count: 2 },
    ] {
        let menu = build_menu(
            target,
            false,
            Some("Undo move"),
            &shortcuts(),
            Default::default(),
        );
        assert!(menu.iter().any(|i| matches!(
            i,
            MenuItem::Action { action: MenuAction::Undo, label, shortcut: Some("Ctrl+Z"), .. }
                if label == "Undo move"
        )));
    }
}

#[test]
fn a_terminal_is_offered_for_folders_only() {
    let launchers = Launchers {
        vscode: true,
        zed: false,
        terminal: true,
    };
    let actions_for = |is_dir| {
        let target = MenuTarget::Entry {
            is_dir,
            symlink: false,
        };
        actions(&build_menu(target, false, None, &shortcuts(), launchers))
    };
    assert!(actions_for(false).contains(&MenuAction::OpenVsCode));
    assert!(!actions_for(false).contains(&MenuAction::OpenTerminal));
    assert!(actions_for(true).contains(&MenuAction::OpenTerminal));
    assert!(!actions_for(true).contains(&MenuAction::OpenZed));
}
