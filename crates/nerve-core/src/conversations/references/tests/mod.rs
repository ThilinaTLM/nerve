use super::github::*;

fn keys(found: Vec<nerve_contracts::ConversationReference>) -> Vec<String> {
    found
        .into_iter()
        .map(|r| format!("{} {}", r.resource_key, r.kind))
        .collect()
}

#[test]
fn remotes_in_url_and_scp_form() {
    let repo = parse_remote("git@github.com:Owner/Repo.git").unwrap();
    assert_eq!((repo.owner.as_str(), repo.repo.as_str()), ("Owner", "Repo"));
    let https = parse_remote("https://GitHub.com/Owner/Repo.git/").unwrap();
    assert_eq!(https, repo);
    assert!(parse_remote("/srv/git/repo").is_none());
    assert!(parse_remote("file:///a/b").is_none());
}

#[test]
fn prompts_name_urls_shorthand_and_cued_numbers() {
    let remotes = [parse_remote("git@github.com:a/b.git").unwrap()];
    let text = "see https://github.com/x/y/pull/3, other/z#4 and PR #5 but not #6\n\
                ```\nissue #7\n```\nissue #8";
    assert_eq!(
        keys(prompt_references(text, &remotes)),
        [
            "github.com/x/y#3 pull_request",
            "github.com/other/z#4 unknown",
            "github.com/a/b#5 pull_request",
            "github.com/a/b#8 issue",
        ]
    );
    assert!(prompt_references("PR #5", &[]).is_empty());
}

#[test]
fn only_real_create_commands_create() {
    let output = "https://github.com/a/b/pull/9\n";
    let created = |source, code| keys(created_references(source, code, output, &[]));
    let command = "cd x && GH_TOKEN=1 timeout -v 60 gh pr create --title 'a'";
    assert_eq!(created(Source::Shell(command), Some(0)).len(), 1);
    assert!(created(Source::Shell(command), Some(1)).is_empty());
    for command in [
        "echo 'gh pr create'",
        "echo timeout 60 gh pr create",
        "cat <<EOF\ngh pr create\nEOF",
        "gh issue create",
        "gh pr view",
    ] {
        assert!(
            created(Source::Shell(command), Some(0)).is_empty(),
            "{command}"
        );
    }
    let python = r#"run(["gh", "pr", "create"])"#;
    assert_eq!(created(Source::Python(python), Some(0)).len(), 1);
    let existing = "a pull request already exists:\nhttps://github.com/a/b/pull/9";
    assert!(created_references(Source::Shell(command), Some(0), existing, &[]).is_empty());
}

#[test]
fn heredocs_and_wrappers_do_not_hide_a_create_command() {
    let output = "https://github.com/a/b/pull/7";
    for command in [
        "cat > /tmp/b <<'EOF'\nThe PR's run.\nEOF\ntimeout 60 gh pr create --body-file /tmp/b",
        "cat <<-EOF > b\n\tit's\n\tEOF\ngh pr create",
        "GH_PROMPT_DISABLED=1 gh pr create --title \"x\"",
        "env -i FOO=1 gh pr create",
        "cat <<< 'x' && gh pr create",
    ] {
        let found = created_references(Source::Shell(command), Some(0), output, &[]);
        assert_eq!(found.len(), 1, "{command}");
    }
}
