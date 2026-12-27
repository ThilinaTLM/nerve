//! `subagent-status.test.ts`. The expected texts are its fixture, which the app's parser
//! tests read too.

use super::*;
use serde_json::json;

const NOW: i64 = 1_767_229_200_000; // 2026-01-01T01:00:00Z

fn ago(ms: i64) -> String {
    nerve_compat::date::to_iso_string(NOW - ms).unwrap()
}

fn command(started: String) -> AsyncBash {
    serde_json::from_value(json!({
        "id": "bash_1", "conversationId": "conv_1", "toolCallId": "tool_1",
        "command": "pnpm test", "workingDirectory": "/work", "processRef": null,
        "status": "running", "exitCode": null, "startedAt": started, "finishedAt": null,
    }))
    .unwrap()
}

fn context(tokens: u64, context_window: u64, percent: Option<f64>) -> ContextUsage {
    ContextUsage {
        tokens: Some(tokens),
        context_window,
        percent,
    }
}

fn child() -> ChildStatus {
    ChildStatus {
        name: "auth-research".into(),
        profile: Some("explore".into()),
        model: "openai/gpt-5.1".into(),
        state: "running",
        background: Vec::new(),
        context: context(34_500, 200_000, Some(34.0)),
        last_activity_at: Some(ago(20_000)),
        running_since: Some(ago(180_000)),
    }
}

#[test]
fn status_texts_match_the_fixture_the_app_parses() {
    let waiting = ChildStatus {
        name: "refresh-fix".into(),
        profile: Some("developer".into()),
        state: "idle",
        background: vec![command(ago(180_000))],
        context: context(0, 0, Some(51.0)),
        last_activity_at: Some(ago(60_000)),
        ..child()
    };
    let unknown = ChildStatus {
        name: "token-store".into(),
        profile: None,
        state: "idle",
        context: context(0, 0, None),
        last_activity_at: None,
        ..child()
    };
    assert_eq!(
        status_list(vec![child(), waiting, unknown], NOW),
        "auth-research · explore · running · ctx 34% · active 20s ago\n\
         refresh-fix · developer · waiting: 1 background command · ctx 51% · 1m ago\n\
         token-store · unknown · idle · ctx n/a · no activity"
    );
    let activity = vec![
        "✓ read src/auth.ts".to_owned(),
        "… bash \"pnpm test\" (3m)".to_owned(),
    ];
    assert_eq!(
        named_status(&child(), "", None, activity, NOW),
        "auth-research · explore · openai/gpt-5.1 · running · ctx 34.5k/200k · run 3m\n\
         Recent activity:\n✓ read src/auth.ts\n… bash \"pnpm test\" (3m)"
    );
}

#[test]
fn waiting_notice_commands_match_the_fixture() {
    let lines = background_lines(&[command(ago(180_000))], NOW);
    assert_eq!(background_label(1), "1 background command");
    assert_eq!(lines, ["\"pnpm test\" running 3m"]);
}

#[test]
fn the_last_message_is_labelled_by_outcome() {
    let named = |state, failure| {
        let child = ChildStatus {
            state,
            running_since: None,
            ..child()
        };
        let text = named_status(&child, "text", failure, Vec::new(), NOW);
        text.split_once('\n').map(|(_, rest)| rest.to_owned())
    };
    let expect = |text: &str| Some(text.to_owned());
    assert_eq!(named("idle", None), expect("Final response:\ntext"));
    assert_eq!(
        named("failed", Some("boom")),
        expect("Outcome: failed: boom\nLast message:\ntext")
    );
    assert_eq!(
        named("interrupted", None),
        expect("Outcome: interrupted\nLast message:\ntext")
    );
    assert_eq!(
        named("stopped", None),
        expect("Outcome: stopped\nLast message:\ntext")
    );
}
