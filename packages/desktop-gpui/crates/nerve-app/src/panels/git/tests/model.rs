use super::*;

fn change(repo: &str, path: &str, index: char, worktree: char) -> Change {
    Change {
        repo: repo.to_string(),
        path: path.to_string(),
        renamed_from: None,
        index,
        worktree,
        staged: index != ' ' && index != '?',
        untracked: index == '?',
    }
}

fn file(repo: &str, area: Area, path: &str) -> GitKey {
    GitKey::File(repo.into(), area, path.into())
}

fn folder(repo: &str, area: Area, path: &str) -> GitKey {
    GitKey::Folder(repo.into(), area, path.into())
}

fn sample() -> Vec<Change> {
    vec![
        change(".", "src/a.rs", 'M', 'M'),
        change(".", "src/ui/b.rs", ' ', 'M'),
        change(".", "README.md", 'A', ' '),
        change(".", "notes.txt", '?', '?'),
    ]
}

fn names(level: &Level) -> Vec<String> {
    level.children.iter().map(|c| c.label.to_string()).collect()
}

fn level<'a>(layout: &'a Layout, parent: &GitKey) -> &'a Level {
    layout
        .levels
        .iter()
        .find(|l| l.parent.as_ref() == Some(parent))
        .unwrap()
}

#[test]
fn files_group_by_section_like_the_web() {
    let changes = sample();
    let staged: Vec<_> = changes.iter().filter(|c| c.in_area(Area::Staged)).collect();
    let unstaged: Vec<_> = changes
        .iter()
        .filter(|c| c.in_area(Area::Unstaged))
        .map(|c| c.path.as_str())
        .collect();
    assert_eq!(staged.len(), 2);
    assert_eq!(unstaged, ["src/a.rs", "src/ui/b.rs", "notes.txt"]);
}

#[test]
fn status_letters_and_tones() {
    let both = change(".", "a", 'M', 'D');
    assert_eq!(status_letter(&both, Area::Staged), 'M');
    assert_eq!(status_letter(&both, Area::Unstaged), 'D');
    assert_eq!(status_tone(&both), Tone::Destructive);
    let untracked = change(".", "a", '?', '?');
    assert_eq!(status_letter(&untracked, Area::Unstaged), '?');
    assert_eq!(status_label(&untracked, Area::Unstaged), "untracked");
    assert_eq!(status_tone(&untracked), Tone::Success);
    let renamed = Change {
        renamed_from: Some("old.rs".into()),
        ..change(".", "new.rs", 'R', ' ')
    };
    assert_eq!(status_tone(&renamed), Tone::Info);
    assert_eq!(
        status_title(&renamed, Area::Staged),
        "renamed · old.rs → new.rs"
    );
    // A staged file with a clean index code falls back to the index letter.
    assert_eq!(
        status_letter(&change(".", "a", 'A', ' '), Area::Unstaged),
        'A'
    );
}

#[test]
fn repo_paths_are_relative_to_the_repository() {
    let nested = change("pkg/a", "pkg/a/src/x.rs", ' ', 'M');
    assert_eq!(nested.repo_path(), "src/x.rs");
    assert_eq!(project_path("pkg/a", "src/x.rs"), "pkg/a/src/x.rs");
    assert_eq!(project_path(".", "src/x.rs"), "src/x.rs");
}

#[test]
fn tree_layout_puts_folders_first_under_both_sections() {
    let layout = layout(&[".".to_string()], &sample(), ViewMode::Tree);
    let roots = &layout.levels[0];
    assert!(roots.parent.is_none());
    assert_eq!(names(roots), ["Staged", "Unstaged"]);
    let unstaged = GitKey::Section(".".into(), Area::Unstaged);
    assert_eq!(names(level(&layout, &unstaged)), ["src", "notes.txt"]);
    let src = folder(".", Area::Unstaged, "src");
    assert_eq!(names(level(&layout, &src)), ["ui", "a.rs"]);
    assert!(
        layout
            .branches
            .contains(&folder(".", Area::Unstaged, "src/ui"))
    );
    // Parents come before their children.
    let position = |k: &GitKey| {
        layout
            .levels
            .iter()
            .position(|l| l.parent.as_ref() == Some(k))
            .unwrap()
    };
    assert!(position(&unstaged) < position(&src));
}

#[test]
fn flat_layout_lists_files_under_the_sections() {
    let layout = layout(&[".".to_string()], &sample(), ViewMode::Flat);
    let unstaged = GitKey::Section(".".into(), Area::Unstaged);
    assert_eq!(
        names(level(&layout, &unstaged)),
        ["notes.txt", "a.rs", "b.rs"]
    );
    assert_eq!(layout.branches.len(), 2);
}

#[test]
fn a_clean_tree_keeps_both_sections_empty() {
    let layout = layout(&[".".to_string()], &[], ViewMode::Tree);
    assert_eq!(names(&layout.levels[0]), ["Staged", "Unstaged"]);
    assert!(layout.levels[1..].iter().all(|l| l.children.is_empty()));
    assert_eq!(
        empty_label(Some(&GitKey::Section(".".into(), Area::Staged))),
        "No staged changes"
    );
}

#[test]
fn several_repositories_get_headers_and_clean_ones_no_sections() {
    let repos: Vec<String> = [".", "api", "web"].map(String::from).to_vec();
    let changes = vec![change("api", "api/x.rs", ' ', 'M')];
    let layout = layout(&repos, &changes, ViewMode::Flat);
    assert_eq!(names(&layout.levels[0]), ["project root", "api", "web"]);
    let sections = |r: &str| level(&layout, &GitKey::Repo(r.into())).children.len();
    assert_eq!((sections("."), sections("api"), sections("web")), (0, 2, 0));
    let unstaged = GitKey::Section("api".into(), Area::Unstaged);
    assert_eq!(names(level(&layout, &unstaged)), ["x.rs"]);
}

#[test]
fn counts_cover_sections_and_folders() {
    let counts = counts(&sample());
    assert_eq!(counts[&GitKey::Section(".".into(), Area::Unstaged)], 3);
    assert_eq!(counts[&GitKey::Section(".".into(), Area::Staged)], 2);
    assert_eq!(counts[&folder(".", Area::Unstaged, "src")], 2);
    assert_eq!(counts[&folder(".", Area::Unstaged, "src/ui")], 1);
}

#[test]
fn expansion_defaults_open_and_remembers_collapsed_rows() {
    let branches = vec![
        GitKey::Section(".".into(), Area::Unstaged),
        folder(".", Area::Unstaged, "src"),
        folder(".", Area::Staged, "src"),
    ];
    let mut collapsed = HashMap::new();
    assert_eq!(expanded_keys(&branches, &collapsed).len(), 3);
    let changed = sync_collapsed(&mut collapsed, &branches, |k| {
        *k != folder(".", Area::Unstaged, "src")
    });
    assert_eq!(changed, ["."]);
    assert_eq!(collapsed["."], HashSet::from(["unstaged:src".to_string()]));
    assert_eq!(expanded_keys(&branches, &collapsed).len(), 2);
    // Opening it again clears it; a folder that is not shown keeps its state.
    let changed = sync_collapsed(&mut collapsed, &branches[..1], |_| true);
    assert!(changed.is_empty());
    sync_collapsed(&mut collapsed, &branches, |_| true);
    assert!(collapsed["."].is_empty());
}

#[test]
fn resolving_rows_to_files() {
    let changes = sample();
    let ids = |keys: &[GitKey]| {
        resolve(keys, &changes)
            .into_iter()
            .map(|e| format!("{}:{}", e.area.id(), e.path))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ids(&[folder(".", Area::Unstaged, "src")]),
        ["unstaged:src/a.rs", "unstaged:src/ui/b.rs"]
    );
    assert_eq!(
        ids(&[GitKey::Section(".".into(), Area::Staged)]),
        ["staged:src/a.rs", "staged:README.md"]
    );
    assert_eq!(
        ids(&[file(".", Area::Unstaged, "notes.txt")]),
        ["unstaged:notes.txt"]
    );
    // A folder named like a prefix of another does not capture it.
    assert!(ids(&[folder(".", Area::Unstaged, "sr")]).is_empty());
    assert_eq!(ids(&[GitKey::Repo(".".into())]).len(), 5);
}

#[test]
fn plans_take_the_right_section_and_send_each_file_once() {
    let changes = sample();
    let all = resolve(&[GitKey::Repo(".".into())], &changes);
    let paths = |op| {
        plan(op, &all)
            .into_iter()
            .map(|t| t.path)
            .collect::<Vec<_>>()
    };
    assert_eq!(paths(Op::Stage), ["src/a.rs", "src/ui/b.rs", "notes.txt"]);
    assert_eq!(paths(Op::Unstage), ["src/a.rs", "README.md"]);
    // src/a.rs is in both sections but discarded once.
    assert_eq!(paths(Op::Discard).len(), 4);
}

#[test]
fn dropping_moves_files_from_the_other_section_of_the_same_repository() {
    let staged = GitKey::Section(".".into(), Area::Staged);
    let unstaged = GitKey::Section(".".into(), Area::Unstaged);
    let from_unstaged = [
        file(".", Area::Unstaged, "a"),
        folder(".", Area::Unstaged, "d"),
    ];
    assert_eq!(drop_op(&staged, &from_unstaged), Some(Op::Stage));
    assert_eq!(
        drop_op(&folder(".", Area::Staged, "x"), &from_unstaged),
        Some(Op::Stage)
    );
    assert_eq!(drop_op(&unstaged, &from_unstaged), None);
    assert_eq!(
        drop_op(&unstaged, &[file(".", Area::Staged, "a")]),
        Some(Op::Unstage)
    );
    assert_eq!(
        drop_op(&staged, &[file("other", Area::Unstaged, "a")]),
        None
    );
    assert_eq!(drop_op(&GitKey::Repo(".".into()), &from_unstaged), None);
}

#[test]
fn discard_messages_follow_the_web() {
    let (title, text) = discard_message(&[file(".", Area::Unstaged, "a.rs")], 1);
    assert_eq!(title, "Discard change?");
    assert_eq!(
        text,
        "This will permanently discard all uncommitted changes for a.rs."
    );
    let (_, text) = discard_message(&[folder(".", Area::Unstaged, "src")], 2);
    assert_eq!(
        text,
        "This will permanently discard 2 changed files in src."
    );
    let (title, text) = discard_message(&[GitKey::Section(".".into(), Area::Staged)], 3);
    assert_eq!(title, "Discard changes?");
    assert_eq!(text, "This will permanently discard all 3 staged changes.");
    let (_, text) = discard_message(
        &[file(".", Area::Staged, "a"), file(".", Area::Staged, "b")],
        2,
    );
    assert_eq!(
        text,
        "This will permanently discard uncommitted changes in 2 files."
    );
}

fn kinds(items: &[MenuItem]) -> Vec<MenuKind> {
    items
        .iter()
        .filter_map(|i| match i {
            MenuItem::Action { kind, .. } => Some(*kind),
            MenuItem::Separator => None,
        })
        .collect()
}

#[test]
fn a_file_menu_offers_its_section_action_and_path_actions() {
    let changes = sample();
    let keys = [file(".", Area::Staged, "README.md")];
    let items = menu_items(&keys, &resolve(&keys, &changes));
    assert_eq!(
        kinds(&items),
        [
            MenuKind::OpenDiff,
            MenuKind::OpenFile,
            MenuKind::Unstage,
            MenuKind::Discard,
            MenuKind::Stash,
            MenuKind::Mention,
            MenuKind::CopyPath,
            MenuKind::CopyRelativePath,
            MenuKind::OpenWithDefault,
            MenuKind::ShowInFileManager,
        ]
    );
}

#[test]
fn a_section_menu_acts_on_everything_and_has_no_paths() {
    let changes = sample();
    let keys = [GitKey::Section(".".into(), Area::Unstaged)];
    let items = menu_items(&keys, &resolve(&keys, &changes));
    assert_eq!(
        items,
        [
            MenuItem::Action {
                kind: MenuKind::Stage,
                label: "Stage all".into()
            },
            MenuItem::Action {
                kind: MenuKind::Discard,
                label: "Discard all".into()
            },
            MenuItem::Action {
                kind: MenuKind::Stash,
                label: "Stash all".into()
            },
        ]
    );
}

#[test]
fn a_mixed_selection_offers_both_stage_and_unstage_but_no_single_file_actions() {
    let changes = sample();
    let keys = [
        file(".", Area::Unstaged, "notes.txt"),
        file(".", Area::Staged, "README.md"),
    ];
    let k = kinds(&menu_items(&keys, &resolve(&keys, &changes)));
    assert!(k.contains(&MenuKind::Stage) && k.contains(&MenuKind::Unstage));
    assert!(!k.contains(&MenuKind::OpenWithDefault));
    assert!(k.contains(&MenuKind::Mention));
}

#[test]
fn a_deleted_file_cannot_be_opened() {
    let changes = vec![change(".", "gone.rs", ' ', 'D')];
    let keys = [file(".", Area::Unstaged, "gone.rs")];
    let k = kinds(&menu_items(&keys, &resolve(&keys, &changes)));
    assert!(!k.contains(&MenuKind::OpenWithDefault));
    assert!(k.contains(&MenuKind::ShowInFileManager));
}

#[test]
fn copied_paths_are_absolute_or_relative() {
    let paths = vec!["a/b.rs".to_string(), "c".to_string()];
    assert_eq!(copy_text(&paths, "/p/", false), "/p/a/b.rs\n/p/c");
    assert_eq!(copy_text(&paths, "/p", true), "a/b.rs\nc");
    assert_eq!(
        key_paths(&[
            file("pkg", Area::Staged, "x"),
            file("pkg", Area::Unstaged, "x"),
            GitKey::Section("pkg".into(), Area::Staged),
        ]),
        [("pkg/x".to_string(), false)]
    );
}

#[test]
fn view_modes_round_trip() {
    for mode in [ViewMode::Tree, ViewMode::Flat] {
        assert_eq!(ViewMode::parse(mode.as_str()), Some(mode));
        assert_ne!(mode.toggled(), mode);
    }
    assert_eq!(ViewMode::parse("grid"), None);
}

#[test]
fn ignored_paths_are_not_changes() {
    assert!(change(".", "target/", '!', '!').is_ignored());
    assert!(!change(".", "a", 'M', ' ').is_ignored());
    assert!(!change(".", "new", '?', '?').is_ignored());
}

#[test]
fn changes_meta_follows_the_loaded_file_list() {
    assert_eq!(changes_meta(false, 75, 0), None);
    assert_eq!(changes_meta(true, 0, 0).as_deref(), Some("none"));
    assert_eq!(changes_meta(true, 3, 0).as_deref(), Some("3"));
    assert_eq!(
        changes_meta(true, 3, 1).as_deref(),
        Some("3 \u{b7} 1 staged")
    );
}

#[test]
fn a_superseded_refresh_is_not_an_error() {
    let protocol = |message: &str| nerve_client::ClientError::Protocol {
        code: "InternalError".into(),
        message: message.into(),
    };
    assert!(is_superseded(&protocol("Git refresh superseded")));
    assert!(!is_superseded(&protocol("Not a git repository")));
    assert!(!is_superseded(&nerve_client::ClientError::Timeout));
}

#[test]
fn not_a_repository_needs_a_finished_discovery() {
    assert!(!not_a_repository(false, false, 0));
    assert!(!not_a_repository(true, true, 0));
    assert!(!not_a_repository(true, false, 2));
    assert!(not_a_repository(true, false, 0));
}
