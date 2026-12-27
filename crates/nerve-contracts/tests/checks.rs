//! Cases of the reference's `packages/contracts/test` for what is written by
//! hand: checks, transforms and the helpers beside the schemas. The zod corpus
//! covers the shapes.

use nerve_contracts::paths::{ProjectPathError, ProjectPathOptions, parse_project_relative};
use nerve_contracts::speech_stream::{self, SpeechFrame, SpeechFrameDecoder};
use nerve_contracts::{
    Contract, CreationPreferencesMutation, Guard, LaunchDefinitionFile, PermissionException,
    PermissionRuleSet, SpeechStreamError, SpeechStreamHeader, TargetMatcher, ThemeFile,
    check_public, lifecycle, normalize,
};
use serde_json::{Value, json};

/// `path: message` of every issue.
fn refusals<T: Contract>(value: Value) -> Vec<String> {
    match normalize::<T>(&value) {
        Ok(_) => Vec::new(),
        Err(issues) => issues
            .0
            .iter()
            .map(|issue| format!("{}: {}", issue.dotted_path(), issue.message))
            .collect(),
    }
}

#[test]
fn project_relative_paths() {
    use ProjectPathError as E;
    let none = ProjectPathOptions::default();
    let dots = ProjectPathOptions {
        allow_dot: true,
        ..none
    };
    let root = ProjectPathOptions {
        allow_empty: true,
        ..dots
    };
    let trim = ProjectPathOptions {
        trim_trailing_slash: true,
        ..none
    };
    for (input, options, expected) in [
        ("a/b", none, Ok("a/b")),
        ("a\\b", none, Ok("a/b")),
        ("", none, Err(E::Empty)),
        (".", none, Err(E::DotSegment)),
        ("a/./b", none, Err(E::DotSegment)),
        ("./a/./b", dots, Ok("a/b")),
        (".", dots, Err(E::Empty)),
        (".", root, Ok("")),
        ("a/../b", dots, Err(E::ParentSegment)),
        ("a//b", none, Err(E::EmptySegment)),
        ("a/", none, Err(E::EmptySegment)),
        ("a//", trim, Ok("a")),
        ("/a", none, Err(E::Absolute)),
        ("\\\\host\\x", none, Err(E::Absolute)),
        ("C:/x", none, Err(E::Drive)),
        ("C:foo", none, Err(E::Drive)),
        ("a\0b", none, Err(E::Nul)),
    ] {
        let read = parse_project_relative(input, options);
        assert_eq!(read.as_deref(), expected.as_ref().map(|s| *s), "{input:?}");
    }
}

#[test]
fn speech_frames_split_anywhere_decode() {
    let header: SpeechStreamHeader =
        serde_json::from_value(json!({ "sampleRate": 24000, "channels": 1, "format": "s16le" }))
            .unwrap();
    let error = SpeechStreamError {
        code: "X".into(),
        message: "boom".into(),
    };
    let samples = [0, 1, -1, i16::MAX, i16::MIN];
    let body = [
        speech_stream::encode_header(&header),
        speech_stream::encode_mark(0, 4_000_000_000),
        speech_stream::encode_pcm(&samples),
        speech_stream::encode_error(&error),
        speech_stream::encode_end(),
    ]
    .concat();
    let mut decoder = SpeechFrameDecoder::default();
    let mut frames = Vec::new();
    for part in body.chunks(3) {
        decoder.push(part);
        while let Some(frame) = decoder.next_frame().unwrap() {
            frames.push(frame);
        }
    }
    assert!(!decoder.has_partial_frame());
    assert_eq!(
        frames,
        [
            SpeechFrame::Header { sample_rate: 24000 },
            SpeechFrame::Mark {
                start: 0,
                end: 4_000_000_000
            },
            SpeechFrame::Pcm(samples.to_vec()),
            SpeechFrame::Error {
                code: "X".into(),
                message: "boom".into()
            },
            SpeechFrame::End,
        ]
    );
    decoder.push(&[9, 0, 0, 0, 0]);
    assert!(decoder.next_frame().is_err());
}

#[test]
fn notices_are_bounded_and_carry_no_secrets() {
    let long = "x".repeat(16_385);
    assert!(check_public(&json!({ "text": long }), Guard::Public).is_err());
    assert!(check_public(&json!({ "text": long }), Guard::Content).is_ok());
    assert!(check_public(&json!({ "text": "x".repeat(1024 * 1024) }), Guard::Content).is_err());
    for data in [
        json!({ "apiKey": "k" }),
        json!({ "a": [{ "client_secret": "s" }] }),
        json!({ "url": "https://user:pw@example.com/x" }),
        json!({ "list": vec![0; 257] }),
    ] {
        assert!(check_public(&data, Guard::Content).is_err(), "{data}");
    }
    assert!(check_public(&json!({ "tokenCount": 3, "secretary": "x" }), Guard::Public).is_ok());
    let mut deep = json!(1);
    for _ in 0..12 {
        deep = json!({ "a": deep });
    }
    assert!(check_public(&deep, Guard::Public).is_ok());
    assert!(check_public(&json!({ "a": deep }), Guard::Public).is_err());
}

#[test]
fn finished_tool_calls_do_not_move() {
    use nerve_contracts::ToolCallStatus as S;
    assert!(lifecycle::tool_call_can_transition(
        S::Committed,
        S::Running
    ));
    assert!(!lifecycle::tool_call_can_transition(S::Running, S::Denied));
    assert!(lifecycle::is_terminal_tool_status(S::Denied));
    assert!(!lifecycle::tool_call_can_transition(
        S::Completed,
        S::Running
    ));
}

fn exception(tool: &str, rule: &str) -> Vec<String> {
    refusals::<PermissionException>(json!({
        "id": "exception_1", "tool": tool, "effect": "allow", "rule": rule,
    }))
}

#[test]
fn permission_exceptions_fit_their_tool() {
    assert!(exception("read", "src/**").is_empty());
    assert!(exception("quick_script", "search.*").is_empty());
    for (tool, rule) in [
        ("read", "../x"),
        ("bash", "*"),
        ("web_fetch", "example.com"),
        ("quick_script", "search web"),
        ("subagent_prompt", "x"),
        ("bash", "a\nb"),
    ] {
        assert!(!exception(tool, rule).is_empty(), "{tool} {rule:?}");
    }
    assert!(exception("jira_search", "*")[0].starts_with("tool: Not a core tool."));
}

#[test]
fn rule_sets_have_unique_overridable_rules() {
    let rule = |id: &str, enforcement: &str| {
        json!({
            "id": id, "enabled": true, "enforcement": enforcement, "priority": 1,
            "when": {}, "decision": "prompt",
        })
    };
    let refused = refusals::<PermissionRuleSet>(json!({
        "schemaVersion": 1, "id": "mine", "name": "Mine", "source": "user", "enabled": true,
        "rules": [rule("a", "overridable"), rule("a", "guardrail"), rule("b", "overridable")],
    }));
    for expected in [
        "rules.1.id: Rule IDs must be unique within their owning source.",
        "rules.2.priority: Priorities must be unique within each enforcement class.",
        "rules.1.enforcement: Rule sets may contain only overridable rules.",
    ] {
        assert!(refused.iter().any(|r| r == expected), "{refused:?}");
    }
    assert_eq!(
        refusals::<TargetMatcher>(json!({ "kind": "url", "scope": "exact" })),
        [": Path scope and root require a path target matcher."]
    );
}

#[test]
fn launch_folders_form_a_tree() {
    let folder = |id: &str, label: &str, parent: Value, order: u32| json!({ "id": id, "label": label, "parentFolderId": parent, "order": order });
    let a = folder("launchfolder_a", "A", Value::Null, 0);
    let file = |folders: Value| json!({ "version": 2, "folders": folders, "definitions": [] });
    assert!(refusals::<LaunchDefinitionFile>(file(json!([a]))).is_empty());
    for folders in [
        json!([folder("launchfolder_a", "A", Value::Null, 1)]),
        json!([folder("launchfolder_a", " A ", Value::Null, 0)]),
        json!([folder(
            "launchfolder_a",
            "A",
            json!("launchfolder_missing"),
            0
        )]),
        json!([folder("launchfolder_a", "A", json!("launchfolder_a"), 0)]),
        json!([a, folder("launchfolder_b", "a", Value::Null, 1)]),
        json!([a, folder("launchfolder_a", "A", Value::Null, 1)]),
    ] {
        assert!(
            !refusals::<LaunchDefinitionFile>(file(folders.clone())).is_empty(),
            "{folders}"
        );
    }
}

#[test]
fn creation_preferences_do_not_change_what_they_reset() {
    let mutation = |changes: Value| {
        refusals::<CreationPreferencesMutation>(json!({
            "expectedRevision": 0, "expectedDigest": "missing", "changes": changes,
            "resets": ["/overrides/scopedModels"],
        }))
    };
    assert!(mutation(json!({})).is_empty());
    assert_eq!(
        mutation(json!({ "scopedModels": [] })),
        [": Overlapping creation preference operations"]
    );
}

#[test]
fn theme_colours_cannot_carry_css() {
    let file = |colour: &str| {
        let tokens: serde_json::Map<String, Value> = [
            "background",
            "foreground",
            "primary",
            "success",
            "warning",
            "info",
            "destructive",
            "destructive-solid",
            "syntax-variable",
            "syntax-punctuation",
            "syntax-comment",
            "syntax-keyword",
            "syntax-string",
            "syntax-number",
            "syntax-function",
            "syntax-type",
            "syntax-property",
        ]
        .iter()
        .map(|name| (name.to_string(), json!(colour)))
        .collect();
        json!({ "id": "night", "label": "Night", "kind": "dark", "tokens": tokens })
    };
    for good in ["#fff", "OKLCH(0.5 0.1 200deg / 50%)"] {
        assert!(refusals::<ThemeFile>(file(good)).is_empty(), "{good}");
    }
    for bad in ["url(x)", "var(--a)", "red; color: blue", "rgb(calc(1))"] {
        assert!(!refusals::<ThemeFile>(file(bad)).is_empty(), "{bad}");
    }
}

/// What a stored value of an older release reads as. Rows are read with serde alone,
/// settings and project files through their contract.
#[test]
fn stored_values_of_older_releases_decode() {
    use nerve_contracts::shape::{Contract, decode};
    use serde::Serialize;
    use serde::de::DeserializeOwned;
    use serde_json::{Value, json};

    fn row<T: Contract + DeserializeOwned + Serialize>(stored: &Value) -> Value {
        serde_json::to_value(serde_json::from_value::<T>(stored.clone()).unwrap()).unwrap()
    }
    fn file<T: Contract + DeserializeOwned + Serialize>(stored: &Value) -> Value {
        serde_json::to_value(decode::<T>(stored).unwrap()).unwrap()
    }
    type Read = fn(&Value) -> Value;
    let time = "2026-01-01T00:00:00.000Z";
    let cases: [(Read, Value, &str, Value); 5] = [
        (
            row::<nerve_contracts::Supervision>,
            json!({ "decision": "allow", "effectiveRisk": "network", "suggestedRules": [], "authority": {} }),
            "/effectiveRisk",
            json!("external_read"),
        ),
        (
            row::<nerve_contracts::Interaction>,
            json!({ "kind": "user_input", "request": { "question": "Which?" } }),
            "/request/questions/0/id",
            json!("answer"),
        ),
        (
            row::<nerve_contracts::Interaction>,
            json!({ "kind": "user_input", "request": { "questions": [{ "question": "Which?" }] } }),
            "/request/questions/0/id",
            json!("q1"),
        ),
        (
            file::<nerve_contracts::SettingsTools>,
            json!({
                "disabled": ["explore", "subagent_new"],
                "bash": { "autoPromotion": { "enabled": true, "afterMs": 1 } },
                "pythonExec": {},
                "planPresent": { "approvalProfile": "developer" },
            }),
            "/disabled",
            json!(["subagent_prompt", "subagent_status", "subagent_stop"]),
        ),
        (
            file::<nerve_contracts::LaunchDefinitionV1File>,
            json!({ "version": 1, "definitions": [{
                "id": "launchdef_a", "label": "a", "command": "true", "createdAt": time, "updatedAt": time,
                "scope": { "kind": "project", "projectId": "proj_a" },
            }] }),
            "/definitions/0/scope",
            json!({ "kind": "project" }),
        ),
    ];
    for (read, stored, pointer, expected) in cases {
        assert_eq!(read(&stored).pointer(pointer), Some(&expected), "{stored}");
    }
}
