use super::*;

fn kinds(text: &str) -> Vec<(MentionKind, String)> {
    recognize_mentions(text)
        .into_iter()
        .map(|m| (m.kind, m.label))
        .collect()
}

#[test]
fn recognises_paths_images_and_directories() {
    let text = "see @/home/me/shot.png and @src/main.rs in @src/";
    let found = recognize_mentions(text);
    assert_eq!(found[0].range, 4..22);
    assert_eq!(found[0].kind, MentionKind::Image);
    assert_eq!(found[0].label, "shot.png");
    assert_eq!(found[0].title, "/home/me/shot.png");
    assert_eq!(found[1].kind, MentionKind::File);
    assert_eq!(found[1].label, "main.rs");
    assert_eq!(found[2].kind, MentionKind::Directory);
    assert_eq!(found[2].label, "src");
}

#[test]
fn leaves_trailing_punctuation_outside() {
    let found = recognize_mentions("open @README.md.");
    assert_eq!(found[0].range, 5..15);
}

#[test]
fn recognises_named_and_numbered_mentions() {
    assert_eq!(
        kinds("@skill:nerve-qa @pr:12 @issue:7 @agent:explore"),
        vec![
            (MentionKind::Skill, "nerve-qa".into()),
            (MentionKind::PullRequest, "#12".into()),
            (MentionKind::Issue, "#7".into()),
            (MentionKind::AgentProfile, "explore".into()),
        ]
    );
    assert_eq!(
        kinds("@https://github.com/nervekit/nerve/pull/724"),
        vec![(MentionKind::PullRequest, "#724".into())]
    );
}

#[test]
fn recognises_repositories_and_worktrees_by_path() {
    assert_eq!(
        kinds("@repo:apps/web, @worktree:.nerve/worktrees/fix-1 @repo:./ @repo: @repo:.."),
        vec![
            (MentionKind::Repository, "web".into()),
            (MentionKind::Worktree, "fix-1".into()),
            (MentionKind::Repository, "Project folder".into()),
        ]
    );
}

#[test]
fn ignores_bare_words_emails_and_mid_word_at() {
    assert!(recognize_mentions("@alice").is_empty());
    assert!(recognize_mentions("me@example.com").is_empty());
    assert!(recognize_mentions("@a//b.rs").is_empty());
    assert!(recognize_mentions("@..").is_empty());
}

#[test]
fn nested_repository_paths_keep_their_prefix() {
    assert_eq!(project_relative(".", "src/a.rs"), "src/a.rs");
    assert_eq!(
        project_relative("apps/web", "src/a.rs"),
        "apps/web/src/a.rs"
    );
    assert_eq!(project_relative("apps/web", ""), "apps/web");
}

#[test]
fn recognises_windows_paths() {
    // What pasting an image and attaching a file insert on Windows.
    let pasted = r"C:\Users\me\.nerve\images\attachment-20270101T101112Z.png";
    let text = format!("see @{pasted}, ok");
    let found = recognize_mentions(&text);
    assert_eq!(found.len(), 1);
    assert_eq!(&text[found[0].range.clone()], format!("@{pasted}"));
    assert_eq!(found[0].title, pasted);
    assert_eq!(found[0].label, "attachment-20270101T101112Z.png");
    assert_eq!(found[0].kind, MentionKind::Image);
    assert_eq!(
        kinds(
            r"@d:/work/main.rs @E:\work\ @\\nas\team$\plan(1).md @src\main.rs @C:\Users\JOS~1\a&b.txt"
        ),
        vec![
            (MentionKind::File, "main.rs".into()),
            (MentionKind::Directory, "work".into()),
            (MentionKind::File, "plan(1).md".into()),
            (MentionKind::File, "main.rs".into()),
            (MentionKind::File, "a&b.txt".into()),
        ]
    );
    assert!(recognize_mentions(r"@C: @C:main @x:\a:b @C:\a\\b").is_empty());
}

#[test]
fn recognises_what_path_reference_writes() {
    use crate::composer::completion::path_reference;
    for (path, label) in [
        (r"C:\Users\John Smith\.nerve\images\shot.png", "shot.png"),
        ("/home/me/My Files/shot 1.png", "shot 1.png"),
        ("/home/me/a \"b\" c.png", "a \"b\" c.png"),
        ("/home/josé/é.png", "é.png"),
    ] {
        let token = path_reference(path);
        let text = format!("see {token}. Then");
        let found = recognize_mentions(&text);
        assert_eq!(found.len(), 1, "{path}");
        assert_eq!(&text[found[0].range.clone()], token);
        assert_eq!(found[0].title, path);
        assert_eq!(found[0].label, label);
        assert_eq!(found[0].kind, MentionKind::Image);
    }
    assert!(recognize_mentions("\"@alice said hi\" \"@a b/c").is_empty());
}
