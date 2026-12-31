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
