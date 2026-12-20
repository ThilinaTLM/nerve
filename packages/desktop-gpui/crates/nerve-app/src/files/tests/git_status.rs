use super::*;

fn status(path: &str, index: char, worktree: char, untracked: bool) -> FileStatus {
    FileStatus {
        path: path.into(),
        index,
        worktree,
        untracked,
    }
}

fn label(index: char, worktree: char, untracked: bool) -> Option<&'static str> {
    file_decoration(&status("f", index, worktree, untracked)).map(|d| d.label)
}

#[test]
fn badges_follow_the_web_rules() {
    assert_eq!(label(' ', 'M', false), Some("M"));
    assert_eq!(label('M', ' ', false), Some("M"));
    assert_eq!(label('A', ' ', false), Some("A"));
    assert_eq!(label('?', '?', true), Some("U"));
    assert_eq!(label('R', ' ', false), Some("R"));
    assert_eq!(label(' ', 'D', false), Some("D"));
    assert_eq!(label(' ', ' ', false), None);
}

#[test]
fn conflicts_beat_everything() {
    assert_eq!(label('U', 'U', false), Some("!"));
    assert_eq!(label('A', 'A', false), Some("!"));
    assert_eq!(label('D', 'M', false), Some("!"));
    assert_eq!(label('M', 'D', false), Some("!"));
}

#[test]
fn ignored_has_no_badge_and_dims() {
    let d = file_decoration(&status("f", '!', '!', false)).unwrap();
    assert!(d.ignored && d.label.is_empty() && d.tone == Tone::Neutral);
}

#[test]
fn folders_take_the_most_important_child_tone() {
    let decorations = Decorations::index(&[
        status("src/a/new.rs", '?', '?', true),
        status("src/a/b.rs", ' ', 'M', false),
        status("src/gone.rs", ' ', 'D', false),
    ]);
    let src = decorations.get("src").unwrap();
    assert_eq!(src.tone, Tone::Destructive);
    assert_eq!(src.title, "Contains deleted files");
    // `src/a` holds an untracked (success) and a modified (warning) file.
    assert_eq!(decorations.get("src/a").unwrap().tone, Tone::Warning);
    assert_eq!(decorations.get("src/a/new.rs").unwrap().label, "U");
}

#[test]
fn an_ignored_path_does_not_decorate_its_ancestors() {
    let decorations = Decorations::index(&[status(".nerve/data/", '!', '!', false)]);
    assert!(decorations.get(".nerve").is_none());
    // But its contents inherit the dimming; a trailing slash is dropped.
    assert!(decorations.get(".nerve/data").unwrap().ignored);
    assert!(decorations.get(".nerve/data/x/y.txt").unwrap().ignored);
}

#[test]
fn the_git_folder_is_always_dim() {
    let decorations = Decorations::default();
    assert!(decorations.get(".git/HEAD").unwrap().ignored);
    assert!(decorations.get("src").is_none());
}

#[test]
fn the_listing_decides_dimming_before_git() {
    let ignored = file_decoration(&status("f", '!', '!', false));
    assert!(!is_entry_dimmed(Some(false), ignored.as_ref()));
    assert!(is_entry_dimmed(None, ignored.as_ref()));
    assert!(!is_entry_dimmed(None, None));
}

#[test]
fn describes_status_errors() {
    assert_eq!(describe_status_errors(&[]), None);
    let text =
        describe_status_errors(&[(".".into(), "boom".into()), ("sub".into(), "x".into())]).unwrap();
    assert_eq!(
        text,
        "Git status is incomplete for the project repository: boom (+1 more)"
    );
}
