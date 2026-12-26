use super::*;
use serde_json::Value;

/// Expected values, written by the TypeScript server before it was removed.
fn golden() -> Value {
    serde_json::from_str(include_str!("title.golden")).unwrap()
}

#[test]
fn titles_match_the_reference() {
    for case in golden()["titles"].as_array().unwrap() {
        let input = case[0].as_str().unwrap();
        assert_eq!(derive_title(input), case[1].as_str().unwrap(), "{input:?}");
    }
}

#[test]
fn model_input_and_answers_match_the_reference() {
    let golden = golden();
    for case in golden["inputs"].as_array().unwrap() {
        let input = case[0].as_str().unwrap();
        let prepared = prepare_input(input);
        assert_eq!(prepared, case[1].as_str().unwrap(), "{input:?}");
        assert_eq!(has_meaningful_input(&prepared), case[2], "{input:?}");
    }
    for case in golden["answers"].as_array().unwrap() {
        let output = case[0].as_str().unwrap();
        let source = case[1].as_str().unwrap();
        assert_eq!(
            validate_title(output, source).as_deref(),
            case[2].as_str(),
            "{output:?}"
        );
    }
}

// `conversations/conversation-title.test.ts` and `ai-title.test.ts`

use super::images::IMAGE;

fn titles(cases: &[(&str, &str)]) {
    for (prompt, expected) in cases {
        assert_eq!(derive_title(prompt), *expected, "{prompt:?}");
    }
}

fn length(title: &str) -> usize {
    title.chars().count()
}

#[test]
fn an_actionable_request_wins_over_paths_logs_and_execution_details() {
    titles(&[
        (
            "$ pnpm test\npackages/workbench-app/src/main.ts:12\nPlease refactor the settings page to make loading clearer.",
            "Refactor the settings page to make loading clearer",
        ),
        (
            "```\n$ git status --short\n M src/app.ts\n```\nOpen a pull request for the current work:\n1. Create a branch.\n2. Stage and commit changes.\n3. Push the branch.",
            "Open a pull request for the current work",
        ),
        (
            "Use agent-browser core and dogfood skills.\nLogin as a merchant and create a product.",
            "Login as a merchant and create a product",
        ),
        (
            "2026-07-19T23:15:38.400+05:30 ERROR 603979 --- startup failed\nPlease report the issue.",
            "Report the issue",
        ),
    ]);
}

#[test]
fn identifiers_and_basenames_are_kept_without_inventing_concepts() {
    titles(&[
        ("src/auth/login.ts is broken", "Fix login.ts"),
        (
            "Can you review `AuthService` and its login failures?",
            "Review AuthService and its login failures",
        ),
        (
            "Please update getUserData in src/auth/user-service.ts.",
            "Update getUserData in user-service.ts",
        ),
        (
            "I think the workflow badges we have in README are outofdate? Can you check them?",
            "Workflow badges we have in README are out of date",
        ),
        (
            "## Request\nPlease improve **tool call** error display.",
            "Improve tool call error display",
        ),
        ("How do I configure auth?", "Configure auth"),
    ]);
}

#[test]
fn other_languages_are_kept_and_unicode_output_is_bounded() {
    titles(&[
        (
            "設定画面の読み込み状態を改善してください。",
            "設定画面の読み込み状態を改善してください",
        ),
        (
            "¿Puedes revisar la configuración de autenticación?",
            "¿Puedes revisar la configuración de autenticación",
        ),
    ]);
    let long = format!(
        "Please improve {}without losing context.",
        "😀 multilingual settings ".repeat(8)
    );
    let title = derive_title(&long);
    assert!(length(&title) <= 100);
    assert!(title.starts_with("Improve"));
}

#[test]
fn greetings_and_reference_only_prompts_have_stable_titles() {
    titles(&[
        ("Hi", "General Chat"),
        ("Hello there 👋", "General Chat"),
        (
            "Hi, can you review the settings page?",
            "Review the settings page",
        ),
        ("src/main.ts", "File Review"),
        ("https://example.com/docs", "example.com/docs"),
        ("./screenshot.png", "Image Review"),
        ("  ?  ", "New Conversation"),
    ]);
}

#[test]
fn proposal_references_are_written_as_in_the_reference() {
    titles(&[
        (
            "Review changes in https://github.com/ThilinaTLM/nerve/pull/459",
            "Review changes in PR ThilinaTLM/nerve#459",
        ),
        ("Review ThilinaTLM/nerve#459", "Review ThilinaTLM/nerve#459"),
        ("https://github.com/acme/api/issues/9", "Issue acme/api#9"),
        (
            "Investigate https://acme.atlassian.net/browse/PAY-123",
            "Investigate PAY-123",
        ),
        (
            "Compare packages/client/src/config.ts and packages/server/src/config.ts",
            "Compare client/src/config.ts and server/src/config.ts",
        ),
        (
            "Read https://docs.stripe.com/webhooks/signatures and update our handler",
            "Read docs.stripe.com/webhooks/signatures and update our handler",
        ),
        (
            "Fix packages/ui/src/button.svelte focus ring",
            "Fix button.svelte focus ring",
        ),
        (
            "https://github.com/ThilinaTLM/nerve/pull/459",
            "PR ThilinaTLM/nerve#459",
        ),
        (
            "Review https://github.com/acme/api/pull/12/files#diff-abc",
            "Review PR acme/api#12",
        ),
        (
            "Review https://github.com/acme/api/pull/12 and https://github.com/acme/api/pull/12/files",
            "Review PR acme/api#12",
        ),
        (
            "Compare https://github.com/acme/api/pull/12 with https://github.com/acme/web/pull/34",
            "Compare PR acme/api#12 with PR acme/web#34",
        ),
        (
            "Check whether https://github.com/acme/api/pull/12 fixes https://github.com/acme/api/issues/9",
            "Check whether PR acme/api#12 fixes issue acme/api#9",
        ),
        (
            "Review https://github.com/acme/api/pull/12 but do not merge it",
            "Review PR acme/api#12 but do not merge it",
        ),
        (
            "Review https://github.com/acme/api/pull/12.\nFor background see https://github.com/acme/api/issues/9.",
            "Review PR acme/api#12",
        ),
        (
            "Review [Fix checkout timeout](https://github.com/acme/api/pull/12)",
            "Review PR acme/api#12: Fix checkout timeout",
        ),
        (
            "Review [this](https://github.com/acme/api/pull/12)",
            "Review PR acme/api#12",
        ),
        ("Review #459", "Review #459"),
        (
            "Fix PAY-123 checkout timeout",
            "Fix PAY-123 checkout timeout",
        ),
        (
            "Review https://github.acme.internal/platform/server/pull/42",
            "Review github.acme.internal/platform/server",
        ),
        (
            "Review https://github.com.evil.io/acme/api/pull/1",
            "Review github.com.evil.io/acme/api",
        ),
        (
            "Open https://user:secret@example.com/a?token=abc",
            "Open example.com/a",
        ),
        (
            "Review https://github.com/acme/api/pull/459-invalid",
            "Review github.com/acme/api",
        ),
        ("Fix the HTTP-500 on login", "Fix the HTTP-500 on login"),
    ]);
}

#[test]
fn composer_mentions_and_images_are_marked() {
    titles(&[
        (
            "@image-20261019T173104Z.png Shall we remove the outline from our button",
            &format!("Remove the outline from our button {IMAGE}"),
        ),
        (
            "@image-20261019T154725Z.png @image-20261019T154740Z.png Are these two pull requests related?",
            &format!("Are these two pull requests related {IMAGE}?"),
        ),
        (
            "@queued-compaction.md Review this",
            "Review queued-compaction.md",
        ),
        (
            "@proposals/ Review these and identify which are implemented",
            "Review proposals/ and identify which are implemented",
        ),
    ]);
}

#[test]
fn composer_instructions_and_leading_filler_are_dropped() {
    titles(&[
        (
            "Review the implementation using @skill:team-lead",
            "Review the implementation using",
        ),
        (
            "@command:review Please inspect the settings page",
            "Inspect the settings page",
        ),
        (
            "Review the implementation using @notes:design.md",
            "Review the implementation using",
        ),
        ("Review this @notes:design/file.md", "Review file.md"),
        ("Review this @notes:design\\file.md", "Review file.md"),
        (
            "Looks better we should use cursor pointer. Btw we can do the implementation use @skill:team-lead",
            "Looks better we should use cursor pointer",
        ),
    ]);
    for prefix in [
        "Btw",
        "By the way",
        "Ok",
        "Okay",
        "Also",
        "Btw,",
        "By the way,",
        "Okay, also,",
    ] {
        let prompt = format!("{prefix} please review the settings page");
        assert_eq!(
            derive_title(&prompt),
            "Review the settings page",
            "{prefix}"
        );
    }
}

#[test]
fn protected_reference_edge_cases() {
    let pulls = |separator: &str, count: u32| {
        let urls: Vec<String> = (1..=count)
            .map(|n| format!("https://github.com/acme/api/pull/{n}"))
            .collect();
        format!("Review {}", urls.join(separator))
    };
    titles(&[
        (
            "Fix packages/ui/src/button.svelte. For background see docs/context.md.",
            "Fix button.svelte",
        ),
        (
            "@packages/ui/src/button.svelte Review this",
            "Review button.svelte",
        ),
        (
            "Review https://github.com/acme/api/pull/1, https://github.com/acme/api/pull/2 and https://github.com/acme/api/pull/3",
            "Review PR acme/api#1, PR acme/api#2 and PR acme/api#3",
        ),
        (
            "@image-utils.png Review this",
            &format!("Review this {IMAGE}"),
        ),
        (
            "Review https://www.github.com/acme/api/pull/12/checks?token=secret",
            "Review PR acme/api#12",
        ),
        (
            "https://github.com/acme/api/commit/0123456789abcdef",
            "Commit acme/api@0123456",
        ),
        (
            "Check https://github.com/acme/api/commit/0123456789abcdef",
            "Check commit acme/api@0123456",
        ),
        (
            "Review https://github.com/acme/api/pull/12?x=1, https://github.com/acme/api/pull/12/files#diff",
            "Review PR acme/api#12",
        ),
        (
            "Review <https://github.com/acme/api/pull/12>",
            "Review PR acme/api#12",
        ),
        (
            "Review `https://github.com/acme/api/pull/12`",
            "Review PR acme/api#12",
        ),
        (
            "Review [PR acme/api#12](https://github.com/acme/api/pull/12)",
            "Review PR acme/api#12",
        ),
        (
            "Open https://user:pw@internal.acme.dev:8443/x?token=secret#private",
            "Open internal.acme.dev:8443/x",
        ),
        (
            "Open https://www.example.com:443/docs/guide",
            "Open example.com/docs/guide",
        ),
        (
            "Open https://drive.google.com/file/d/1AbC123/view",
            "Open drive.google.com/file",
        ),
        (
            "Open https://example.com/123456789/secret",
            "Open example.com",
        ),
        (
            "Open https://example.com/a%40token/secret",
            "Open example.com",
        ),
        (
            "Investigate https://acme.atlassian.net/jira/browse/PAY-123?secret=x",
            "Investigate PAY-123",
        ),
        (
            "Review this @queued-compaction.md",
            "Review queued-compaction.md",
        ),
        ("@image-20261019T173104Z.png", "Image Review"),
        ("@pasted-file-20261019T173104Z.txt", "File Review"),
        (
            "![Screenshot](https://example.com/image.png)",
            "Image Review",
        ),
        ("Review https://[bad", "Link Review"),
        (
            "Compare a/b/client/src/config.ts and z/b/server/src/config.ts",
            "Compare client/src/config.ts and server/src/config.ts",
        ),
        (
            "Compare a/shared/src/config.ts and b/shared/src/config.ts",
            "Compare shared/src/config.ts and shared/src/config.ts",
        ),
        (
            &pulls(", ", 5),
            "Review PR acme/api#1, PR acme/api#2 and 3 more",
        ),
        (
            &pulls(" with ", 4),
            "Review PR acme/api#1 with PR acme/api#2 and 2 more",
        ),
    ]);
}

#[test]
fn an_identifier_stays_whole_at_the_ceiling_and_a_label_goes_first() {
    let title = derive_title(
        "Review the unusually complicated authentication and authorization implementation for https://github.com/acme/api/pull/123456789",
    );
    assert!(length(&title) <= 100);
    assert!(title.ends_with("PR acme/api#123456789"), "{title}");
    let label = "lengthy descriptive label ".repeat(8);
    let labelled = format!("Review [{label}](https://github.com/acme/api/pull/12)");
    assert_eq!(derive_title(&labelled), "Review PR acme/api#12");
    let context = "additional background context ".repeat(8);
    let trailing = format!("Review https://github.com/acme/api/pull/12 and {context}");
    assert_eq!(derive_title(&trailing), "Review PR acme/api#12");
}

#[test]
fn cuts_fall_on_grapheme_boundaries() {
    for grapheme in ["👩🏽‍💻", "e\u{301}"] {
        let prefix = format!("Improve {}", "a".repeat(83));
        let title = derive_title(&format!("{prefix}{}", grapheme.repeat(10)));
        assert!(length(&title) <= 100);
        let rest = title.strip_prefix(&prefix).expect("the prefix is kept");
        assert_eq!(rest.replace(grapheme, ""), "");
    }
}

#[test]
fn pasted_logs_and_unfinished_fences_are_bounded_and_ignored() {
    let log = "ERROR: https://github.com/acme/api/pull/12\n".repeat(100_000);
    let prompt = format!("Please fix login failures.\n```\n{log}");
    assert_eq!(derive_title(&prompt), "Fix login failures");
    let fence = format!("```\n{}", "error log ".repeat(100_000));
    assert_eq!(derive_title(&fence), "New Conversation");
}

#[test]
fn malformed_and_sentinel_like_input_never_leaks_placeholders() {
    // A lone surrogate cannot be in a Rust string.
    for input in [
        "https://%",
        "https://[::",
        "https://",
        "\u{E000}999\u{E001}",
        "[broken](https://[bad)",
        "@",
        "~~~\nunfinished",
    ] {
        let title = derive_title(input);
        assert!(length(&title) <= 100);
        assert!(!title.contains(['\u{E000}', '\u{E001}']), "{input:?}");
    }
}

#[test]
fn image_markers_replace_images_once_and_cannot_be_injected() {
    for image in [
        "@/path/screenshot.png",
        "![screen](https://example.com/screen.png)",
        "/tmp/screen.webp",
        "@image-20261019T173104Z.png",
    ] {
        let prompt = format!("Please check this screenshot {image}");
        assert_eq!(
            derive_title(&prompt),
            format!("Check this screenshot {IMAGE}"),
            "{image}"
        );
        assert_eq!(derive_title(image), "Image Review");
    }
    let many = format!(
        "Review {} @/a.png @/b.png",
        "the settings panel ".repeat(15)
    );
    let title = derive_title(&many);
    assert_eq!(title.matches(IMAGE).count(), 1);
    assert!(length(&title) <= 100);
    assert_eq!(
        derive_title(&format!("Fix the button {IMAGE}")),
        "Fix the button"
    );
}

#[test]
fn multi_sentence_prompts_name_the_task() {
    titles(&[
        (
            "Create a new folder qa-sandbox in the project root and build a small Python CLI todo app there: a todo.py module with add/list/done/remove commands storing JSON, a README.md, and unit tests in test_todo.py. Run the tests with python3 -m unittest and fix any failures. Then use grep and read to review your own code, and finish with a short summary. Work step by step with separate tool calls; keep the todo list updated as you go.",
            "Build a small Python CLI todo app",
        ),
        (
            "Refactor the billing invoice export to stream rows. Then run the tests. Finally, review your own changes and finish with a short summary.",
            "Refactor the billing invoice export to stream rows",
        ),
        (
            "Add dark mode to the settings page. Also update the README and work step by step.",
            "Add dark mode to the settings page",
        ),
    ]);
}

#[test]
fn duplicate_words_at_reference_boundaries_are_dropped() {
    titles(&[
        (
            "Can you review this github issue https://github.com/ThilinaTLM/nerve/issues/477",
            "Review this github issue ThilinaTLM/nerve#477",
        ),
        (
            "Review changes in PR https://github.com/ThilinaTLM/nerve/pull/470",
            "Review changes in PR ThilinaTLM/nerve#470",
        ),
        (
            "Review changes in pr https://github.com/acme/api/pull/470",
            "Review changes in PR acme/api#470",
        ),
        (
            "Review this issue ISSUE https://github.com/acme/api/issues/477",
            "Review this issue acme/api#477",
        ),
        ("Review review this issue", "Review this issue"),
        (
            "Review https://github.com/issue/issue/issues/477",
            "Review issue issue/issue#477",
        ),
        (
            "Review PR https://github.com/PR/PR/pull/470",
            "Review PR PR/PR#470",
        ),
        ("Review src/issue/issue.ts", "Review issue.ts"),
    ]);
}

#[test]
fn model_input_drops_scaffolding_labels_images_and_masks_secrets() {
    let result = prepare_input(
        "Fix the button @/screen.png\n```log\nprivate stack\n```\n<attachments>hidden</attachments> api_key=abcdef sk-1234567890123456",
    );
    assert!(result.contains("[image]") && result.contains("[secret]"));
    for hidden in ["private stack", "hidden", "abcdef", "123456"] {
        assert!(!result.contains(hidden), "{result}");
    }
    let credentials = prepare_input(
        "Fix auth with OPENAI_API_KEY=superprivate ACCESS_TOKEN=anotherprivate Authorization: Bearer privatebearer Authorization: Basic cHJpdmF0ZQ== postgres://user:databasepassword@db.local/app",
    );
    for hidden in [
        "superprivate",
        "anotherprivate",
        "privatebearer",
        "cHJpdmF0ZQ",
        "databasepassword",
    ] {
        assert!(!credentials.contains(hidden), "{credentials}");
    }
}

#[test]
fn model_input_samples_start_and_end_under_the_cap() {
    let result = prepare_input(&format!("START {} END", "middle ".repeat(1000)));
    assert!(result.encode_utf16().count() <= 2400);
    assert!(result.starts_with("START") && result.ends_with("END"));
}

#[test]
fn greetings_and_images_have_no_task() {
    for input in ["hello", "hi", "[image]", "thanks"] {
        assert!(!has_meaningful_input(input), "{input}");
    }
    assert!(has_meaningful_input("修复登录页面的按钮"));
}

#[test]
fn invalid_answers_are_refused_without_truncating() {
    let source = "Review acme/api#481 and fix button";
    let long = "x".repeat(81);
    for title in [
        "NONE",
        "",
        "One\nTwo",
        "I cannot help with that",
        "Sorry, I can't",
        &long,
        "Fix #999",
        "Review acme/other",
        "Title: fix button",
        "Fix\u{0}button",
    ] {
        assert_eq!(validate_title(title, source), None, "{title:?}");
    }
    let chinese = "修复登录页面的按钮";
    assert_eq!(
        validate_title(&format!("\"{chinese}\""), chinese).as_deref(),
        Some(chinese)
    );
    let kept = "Review acme/api#481";
    assert_eq!(validate_title(kept, kept).as_deref(), Some(kept));
}

#[test]
fn an_answer_in_an_unused_writing_system_is_refused() {
    let prompt = "[image] What do you think about the current conversation list, the side panel?";
    let russian = "Оценить текущий список бесед в боковой панели";
    assert_eq!(validate_title(russian, prompt), None);
    let english = "Evaluate the conversation list side panel";
    assert_eq!(validate_title(english, prompt).as_deref(), Some(english));
    for (title, source) in [
        ("ログイン画面のボタンを修正", "ログイン画面のボタンを直して"),
        ("Исправить README", "Исправь опечатку в README"),
    ] {
        assert_eq!(validate_title(title, source).as_deref(), Some(title));
    }
}
