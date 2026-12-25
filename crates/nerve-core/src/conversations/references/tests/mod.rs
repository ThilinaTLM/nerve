//! `references/github.test.ts`.

use super::github::*;
use serde_json::{Value, json};

fn prompts(text: &str, remotes: &[&str]) -> Vec<Value> {
    let remotes: Vec<_> = remotes.iter().filter_map(|url| parse_remote(url)).collect();
    prompt_references(text, &remotes)
        .iter()
        .map(|reference| serde_json::to_value(reference).unwrap())
        .collect()
}

fn field<'a>(references: &'a [Value], name: &str) -> Vec<&'a str> {
    references
        .iter()
        .map(|reference| reference[name].as_str().unwrap())
        .collect()
}

fn shell(command: &str, code: i64, output: &str) -> Vec<Value> {
    created_references(Source::Shell(command), Some(code), output, &[])
        .iter()
        .map(|reference| serde_json::to_value(reference).unwrap())
        .collect()
}

fn python(code: &str, output: &str) -> Vec<String> {
    created_references(Source::Python(code), Some(0), output, &[])
        .iter()
        .map(|reference| {
            let reference = serde_json::to_value(reference).unwrap();
            format!(
                "{}:{}",
                reference["kind"].as_str().unwrap(),
                reference["identifier"].as_str().unwrap()
            )
        })
        .collect()
}

const ACME: &str = "https://git.acme.test/Acme/API.git";

#[test]
fn canonical_urls_normalize_identity_and_resolve_comments_to_the_parent() {
    let found = prompts(
        "Review https://github.com/Acme/API/pull/481/files?x=1#discussion_r2 and \
         (https://github.com/Acme/API/issues/2#issuecomment-1).",
        &[],
    );
    assert_eq!(
        field(&found, "resourceKey"),
        ["github.com/acme/api#481", "github.com/acme/api#2"]
    );
    assert_eq!(field(&found, "kind"), ["pull_request", "issue"]);
    assert_eq!(
        field(&found, "url"),
        [
            "https://github.com/Acme/API/pull/481",
            "https://github.com/Acme/API/issues/2",
        ]
    );
    assert!(prompts("https://evil.test/a/b/pull/1", &[]).is_empty());
    let other = prompts("https://git.acme.test/Acme/API/pull/2", &[ACME]);
    assert_eq!(other.len(), 1);
    let plain = prompts("http://github.com/a/b/issues/1", &[]);
    assert_eq!(plain[0]["url"], Value::Null);
}

#[test]
fn shorthand_takes_cues_and_bare_numbers_only_when_unambiguous() {
    let found = prompts("a/b#1 https://github.com/a/b/pull/2 a/b#3", &[]);
    assert_eq!(field(&found, "identifier"), ["1", "2", "3"]);
    let cued = prompts("PR Acme/API#1 issue Acme/API#2 Acme/API#3", &[]);
    assert_eq!(field(&cued, "kind"), ["pull_request", "issue", "unknown"]);
    assert!(prompts("PR #1", &[]).is_empty());
    let other = "https://git.acme.test/Acme/other.git";
    assert!(prompts("PR #1", &[ACME, other]).is_empty());
    let bare = prompts("PR #1", &[ACME]);
    assert_eq!(field(&bare, "resourceKey"), ["git.acme.test/acme/api#1"]);
    assert!(prompts("#1", &[ACME]).is_empty());
    assert_eq!(prompts("PR #1", &[ACME, ACME]).len(), 1);
}

#[test]
fn fenced_code_is_ignored_including_tildes_and_unclosed_fences() {
    let text = "```log\nhttps://github.com/a/b/pull/1\n```\n~~~\na/b#2\n~~~\na/b#3\n```\na/b#4";
    assert_eq!(prompts(text, &[]).len(), 1);
}

#[test]
fn remotes_parse_https_ssh_and_scp_forms() {
    let expected = parse_remote("https://git.acme.test/Acme/API.git").unwrap();
    assert_eq!(
        (expected.owner.as_str(), expected.repo.as_str()),
        ("Acme", "API")
    );
    for url in [
        "ssh://git@git.acme.test/Acme/API.git",
        "ssh://git@git.acme.test:2222/Acme/API.git",
        "git@git.acme.test:Acme/API.git",
    ] {
        assert_eq!(parse_remote(url), Some(expected.clone()), "{url}");
    }
    assert!(parse_remote("/srv/git/repo").is_none());
    assert!(parse_remote("file:///a/b").is_none());
}

#[test]
fn creation_needs_a_successful_create_command_and_a_matching_url() {
    let output = "https://github.com/a/b/pull/1\nhttps://github.com/a/b/pull/2\n\
                  https://github.com/a/b/pull/1";
    let all = shell("gh pr create --title 'hello'", 0, output);
    assert_eq!(field(&all, "identifier"), ["1", "2"]);
    let issue = shell("gh issue create", 0, "https://github.com/a/b/issues/3");
    assert_eq!(issue[0]["relationship"], json!("created"));
    for (command, code, text) in [
        ("gh pr create", 1, output),
        ("gh pr view", 0, output),
        ("echo 'gh pr create'", 0, output),
        ("echo '; gh pr create'", 0, output),
        ("./create-pr.sh", 0, output),
        ("gh pr create", 0, "created!"),
        ("gh issue create", 0, output),
    ] {
        assert!(shell(command, code, text).is_empty(), "{command}");
    }
}

#[test]
fn create_commands_are_found_inside_loops_conditionals_and_groups() {
    let output = "https://github.com/a/b/pull/7";
    for command in [
        "for r in a b; do (cd $r && gh pr create --fill); done",
        "if true; then gh pr create; fi",
        "{ gh pr create; }",
        "url=$(gh pr create --fill)",
        "true || gh pr create",
    ] {
        assert_eq!(shell(command, 0, output)[0]["identifier"], "7", "{command}");
    }
    let both = shell(
        "gh pr create && gh issue create",
        0,
        "https://github.com/a/b/pull/1\nhttps://github.com/a/b/issues/2",
    );
    assert_eq!(field(&both, "kind"), ["pull_request", "issue"]);
}

#[test]
fn heredocs_and_wrappers_do_not_hide_a_create_command() {
    let output = "https://github.com/a/b/pull/7";
    let heredoc = "cat > /tmp/body.md <<'EOF'\nThe candidate's PR run.\nEOF\n";
    let after_heredoc = format!("{heredoc}timeout 60 gh pr create --body-file /tmp/body.md");
    for command in [
        after_heredoc.as_str(),
        "cat <<-EOF > b\n\tit's\n\tEOF\ngh pr create",
        "GH_PROMPT_DISABLED=1 gh pr create --title \"x\"",
        "env -i FOO=1 gh pr create",
        "cat <<< 'x' && gh pr create",
    ] {
        assert_eq!(shell(command, 0, output)[0]["identifier"], "7", "{command}");
    }
    // Ambiguous wrapper chains must stay linear.
    let chain = format!("timeout{}", "\t-!\tA=\ttimeout".repeat(5_000));
    for command in [
        "cat <<EOF\ngh pr create\nEOF",
        "echo timeout 60 gh pr create",
        chain.as_str(),
    ] {
        assert!(shell(command, 0, output).is_empty());
    }
}

#[test]
fn a_pull_request_that_already_exists_is_not_created() {
    let output = "a pull request for branch \"x\" into branch \"main\" already exists:\n\
                  https://github.com/a/b/pull/5\nhttps://github.com/a/b/pull/6";
    let found = shell("gh pr create", 0, output);
    assert_eq!(field(&found, "identifier"), ["6"]);
}

#[test]
fn python_detection_takes_argument_lists_and_command_strings_only() {
    let output = "https://github.com/a/b/pull/1\nhttps://github.com/a/b/pull/2\n\
                  https://github.com/a/b/pull/3";
    let code =
        "for r in repos:\n    subprocess.run([\"gh\", \"pr\", \"create\", \"--title\", t], cwd=r)";
    assert_eq!(
        python(code, output),
        ["pull_request:1", "pull_request:2", "pull_request:3"]
    );
    let system = "os.system('gh issue create --title x')";
    let issue = "https://github.com/a/b/issues/4";
    assert_eq!(python(system, issue), ["issue:4"]);
    for code in [
        "subprocess.run([\"gh\", \"pr\", \"view\"])",
        "print(\"https://github.com/a/b/pull/1\")",
    ] {
        assert!(python(code, output).is_empty());
    }
}

#[test]
fn long_punctuation_suffixes_are_trimmed_without_losing_the_reference() {
    let text = format!("https://github.com/a/b/pull/7{}", "!".repeat(100_000));
    let found = prompts(&text, &[]);
    assert_eq!(field(&found, "url"), ["https://github.com/a/b/pull/7"]);
}

#[test]
fn quoted_and_unterminated_text_cannot_introduce_create_commands() {
    let output = "https://github.com/a/b/pull/7";
    let long = format!("echo \"{}; gh pr create", "\\\"".repeat(100_000));
    for command in [
        long.as_str(),
        "echo 'unterminated; gh pr create",
        r#"echo "escaped \"; gh pr create""#,
        r#"echo "first" 'second; gh pr create'"#,
    ] {
        assert!(shell(command, 0, output).is_empty());
    }
    let command = r#"echo "quoted; gh issue create" && gh pr create --title "a \"quote\"""#;
    assert_eq!(shell(command, 0, output)[0]["identifier"], "7");
}

// `storage/conversation-reference.repository.test.ts`

mod stored {
    use super::*;
    use crate::event::Event;
    use crate::store;
    use crate::tests::fakes::{Harness, eventually};
    use nerve_contracts::{ConversationReference, ConversationReferenceRelationship as Relation};
    use std::time::Duration;

    const AT: &str = "2026-10-01T00:00:00.000Z";

    fn day(day: u32) -> String {
        format!("2026-10-{day:02}T00:00:00.000Z")
    }

    fn reference(text: &str) -> ConversationReference {
        prompt_references(text, &[]).remove(0)
    }

    fn created(text: &str) -> ConversationReference {
        ConversationReference {
            relationship: Relation::Created,
            ..reference(text)
        }
    }

    struct Tree {
        h: Harness,
        root: String,
        child: String,
        grandchild: String,
        sibling: String,
    }

    async fn tree() -> Tree {
        let h = Harness::new().await;
        let root = h.conversation().await;
        let child = h.child(&root).await;
        let grandchild = h.child(&child).await;
        let sibling = h.conversation().await;
        Tree {
            h,
            root,
            child,
            grandchild,
            sibling,
        }
    }

    async fn upsert(
        h: &Harness,
        id: &str,
        reference: ConversationReference,
        event: &str,
        at: String,
    ) -> bool {
        let (id, event) = (id.to_owned(), event.to_owned());
        h.engine
            .unit(move |unit| store::references::upsert(unit.db, &id, &reference, &event, &at))
            .await
            .unwrap()
    }

    async fn summary(h: &Harness, id: &str) -> Value {
        let id = id.to_owned();
        h.db(move |db| {
            let summary = store::conversations::summary(db, &id).unwrap().unwrap();
            serde_json::to_value(summary).unwrap()
        })
        .await
    }

    async fn references(h: &Harness, id: &str) -> Vec<Value> {
        summary(h, id).await["references"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    async fn stored_count(h: &Harness, id: &str) -> usize {
        let ids = vec![id.to_owned()];
        h.db(move |db| {
            store::references::load(db, &ids)
                .unwrap()
                .values()
                .map(Vec::len)
                .sum()
        })
        .await
    }

    /// Lets the extraction of a committed event finish.
    async fn committed(h: &Harness, event: &Event) {
        let event = event.clone();
        h.engine
            .unit(move |unit| {
                unit.extract_references(&event);
                Ok(())
            })
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(30)).await;
    }

    fn event(conversation: &str, id: &str, kind: &str, payload: Value) -> Event {
        serde_json::from_value(json!({
            "id": id, "conversationId": conversation, "sequence": 1,
            "previousEventId": null, "turnId": null, "inputId": null, "createdAt": AT,
            "type": kind, "llmRepresentation": "user", "payload": payload,
        }))
        .unwrap()
    }

    fn prompt(conversation: &str, original: &str) -> Event {
        let payload = json!({
            "text": "system injected a/b#99", "originalText": original,
            "source": "user", "senderConversationId": null,
        });
        event(conversation, "prompt", "user_message", payload)
    }

    fn response(conversation: &str, tool: &str, arguments: Value, output: &str) -> Event {
        let payload = json!({
            "toolName": tool, "arguments": arguments, "outcome": "completed",
            "agentProjection": [{ "type": "text", "text": output }],
            "userProjection": {
                "argsPreview": {},
                "resultPreview": { "content": "", "details": { "exitCode": 0 } },
            },
        });
        event(conversation, "created", "tool_call_response", payload)
    }

    fn notice(conversation: &str, bash: &str, text: &str) -> Event {
        let payload = json!({
            "subtype": "task_result", "producer": bash,
            "task": { "kind": "bash", "id": bash, "exitCode": 0 },
            "outcome": "completed", "text": text, "assetIds": [],
        });
        event(conversation, "async", "system_event", payload)
    }

    async fn command(h: &Harness, conversation: &str, id: &str, command: &str) {
        let row = serde_json::from_value(json!({
            "id": id, "conversationId": conversation, "toolCallId": "tool",
            "command": command, "workingDirectory": "/project", "processRef": "process",
            "status": "completed", "exitCode": 0, "startedAt": AT, "finishedAt": AT,
        }))
        .unwrap();
        h.engine
            .unit(move |unit| Ok(store::async_bash::insert(unit.db, &row)?))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn upserts_only_upgrade_and_go_with_their_conversation() {
        let t = tree().await;
        let h = &t.h;
        let before = summary(h, &t.root).await;
        let found = reference("a/b#1");
        assert!(upsert(h, &t.root, found.clone(), "first", AT.into()).await);
        assert!(!upsert(h, &t.root, found.clone(), "repeat", AT.into()).await);
        let better = ConversationReference {
            kind: reference("PR a/b#1").kind,
            ..created("a/b#1")
        };
        assert!(upsert(h, &t.root, better, "upgrade", day(2)).await);
        assert!(!upsert(h, &t.root, found.clone(), "downgrade", AT.into()).await);
        assert!(upsert(h, &t.sibling, found, "same-resource", AT.into()).await);
        let loaded = references(h, &t.root).await;
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0]["relationship"], "created");
        assert_eq!(loaded[0]["kind"], "pull_request");
        let after = summary(h, &t.root).await;
        assert_eq!(after["updatedAt"], before["updatedAt"]);
        assert_eq!(after["lastUserMessageAt"], Value::Null);
        for id in [&t.sibling, &t.root] {
            h.engine.delete_conversation(id).await.unwrap();
            assert_eq!(stored_count(h, id).await, 0);
        }
    }

    #[tokio::test]
    async fn created_references_come_first_then_the_first_seen() {
        let t = tree().await;
        let h = &t.h;
        for n in 1..=3 {
            let found = reference(&format!("a/b#{n}"));
            upsert(h, &t.root, found, &format!("e{n}"), day(n)).await;
        }
        upsert(h, &t.root, created("PR a/b#1"), "upgrade1", day(10)).await;
        upsert(h, &t.root, created("PR a/b#3"), "upgrade3", day(9)).await;
        let listed = h
            .engine
            .list_conversations(&h.project_id, None)
            .await
            .unwrap();
        let root = listed.iter().find(|row| row.id == t.root).unwrap();
        let root = serde_json::to_value(root).unwrap();
        let found = root["references"].as_array().unwrap();
        assert_eq!(field(found, "identifier"), ["1", "3", "2"]);
    }

    #[tokio::test]
    async fn extraction_reads_the_original_text_of_the_root_and_records_creation_on_it() {
        let t = tree().await;
        let h = &t.h;
        committed(h, &prompt(&t.child, "PR a/b#1")).await;
        assert_eq!(stored_count(h, &t.child).await, 0);
        committed(h, &prompt(&t.root, "PR a/b#1")).await;
        assert_eq!(references(h, &t.root).await[0]["identifier"], "1");
        let count = h.fakes.changes.lock().unwrap().len();
        committed(h, &prompt(&t.root, "PR a/b#1")).await;
        assert_eq!(h.fakes.changes.lock().unwrap().len(), count);
        let call = json!({ "command": "gh pr create" });
        let url = "https://github.com/a/b/pull/1";
        committed(h, &response(&t.grandchild, "bash", call, url)).await;
        for id in [&t.root, &t.grandchild] {
            assert_eq!(references(h, id).await[0]["relationship"], "created");
        }
        for id in [&t.child, &t.sibling] {
            assert_eq!(stored_count(h, id).await, 0);
        }
    }

    #[tokio::test]
    async fn a_settled_background_command_gives_its_output_only() {
        let t = tree().await;
        let h = &t.h;
        let run = "gh issue create --body https://github.com/a/b/issues/99";
        command(h, &t.child, "bash", run).await;
        committed(h, &notice(&t.child, "bash", &format!("{run}\nno URL"))).await;
        assert_eq!(stored_count(h, &t.child).await, 0);
        let report = format!("{run}\nhttps://github.com/Acme/API/issues/5");
        committed(h, &notice(&t.child, "bash", &report)).await;
        assert_eq!(references(h, &t.child).await[0]["identifier"], "5");
        assert_eq!(references(h, &t.root).await[0]["relationship"], "created");
        assert!(references(h, &t.sibling).await.is_empty());
    }

    #[tokio::test]
    async fn a_script_creating_several_pull_requests_records_each() {
        let t = tree().await;
        let h = &t.h;
        let code = "for r in repos:\n    subprocess.run([\"gh\", \"pr\", \"create\"], cwd=r)";
        let output = "db https://github.com/a/db/pull/6\napi https://github.com/a/api/pull/154\n\
                      web https://github.com/a/web/pull/140\n\nProcess exit code 0.";
        let mut event = response(&t.child, "python_exec", json!({ "code": code }), output);
        // The preview hides the first line, and python_exec reports a top-level exit code.
        event.payload["userProjection"]["resultPreview"] =
            json!({ "exitCode": 0, "content": "api https://github.com/a/api/pull/154" });
        committed(h, &event).await;
        for id in [&t.child, &t.root] {
            let found = references(h, id).await;
            assert_eq!(field(&found, "relationship"), ["created"; 3]);
            assert_eq!(
                field(&found, "resourceKey"),
                [
                    "github.com/a/db#6",
                    "github.com/a/api#154",
                    "github.com/a/web#140",
                ]
            );
        }
    }

    #[tokio::test]
    async fn display_casing_comes_from_the_identity_not_the_text() {
        let t = tree().await;
        let h = &t.h;
        for text in ["acme/api#1", "PR Acme/API#1", "acme/api#1"] {
            committed(h, &prompt(&t.root, text)).await;
        }
        let found = references(h, &t.root).await;
        assert_eq!(found[0]["container"], "acme/api");
        assert_eq!(found[0]["resourceKey"], "github.com/acme/api#1");
    }

    #[tokio::test]
    async fn remotes_are_looked_up_only_for_candidates() {
        let t = tree().await;
        let h = &t.h;
        committed(h, &prompt(&t.root, "Please explain this code")).await;
        let view = json!({ "command": "gh pr view" });
        let url = "https://github.com/a/b/pull/1";
        committed(h, &response(&t.root, "bash", view, url)).await;
        command(h, &t.root, "unrelated", "pnpm check").await;
        let report = notice(&t.root, "unrelated", "pnpm check\nOK");
        committed(h, &report).await;
        assert_eq!(h.fakes.knobs().remote_reads, 0);
        committed(h, &prompt(&t.root, "PR #1")).await;
        committed(h, &prompt(&t.root, url)).await;
        let create = json!({ "command": "gh pr create" });
        committed(h, &response(&t.root, "bash", create, url)).await;
        h.engine
            .unit(|unit| {
                unit.db.execute(
                    "UPDATE async_bash SET command = 'gh issue create' WHERE id = 'unrelated'",
                    [],
                )?;
                Ok(())
            })
            .await
            .unwrap();
        committed(h, &report).await;
        eventually!(h.fakes.knobs().remote_reads == 4);
        // A candidate is not sufficient evidence of creation.
        assert_eq!(references(h, &t.root).await.len(), 1);
    }
}
