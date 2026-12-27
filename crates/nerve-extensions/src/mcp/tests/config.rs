//! The reference's `mcp-config.test.ts`.

use super::*;

fn file(value: Value) -> ConfigFile {
    parse(Path::new("p"), &value.to_string())
}

fn entry(config: Value) -> Entry {
    file(json!({ "mcpServers": { "s": config } }))
        .servers
        .remove(0)
}

fn expansion(env: &[(&str, &str)], secrets: &[(&str, &str)]) -> Expansion {
    let own = |pairs: &[(&str, &str)]| {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    };
    Expansion {
        env: own(env),
        secrets: own(secrets),
    }
}

#[test]
fn invalid_entries_are_reported_and_left_out() {
    let parsed = file(json!({ "mcpServers": {
        "fs": { "command": "npx", "args": ["-y", "x", "."] },
        "docs": { "url": "https://example.com/mcp", "headers": { "A": "b" } },
        "broken": { "args": [] },
        "signin": { "url": "https://example.com/mcp", "oauth": {} },
        "bad name": { "command": "x" },
    } }));
    let names: Vec<_> = parsed.servers.iter().map(|s| (&*s.name, s.http)).collect();
    assert_eq!(names, [("fs", false), ("docs", true)]);
    assert_eq!(parsed.problems.len(), 3);
    assert_eq!(
        parsed.problems[1],
        r#"server "signin": "oauth" is not supported (OAuth sign-in is not supported yet; pass a token in headers)"#
    );
    assert!(parse(Path::new("p"), "{").problems[0].starts_with("not valid JSON (at position "));
    assert!(file(json!({ "servers": {} })).problems[0].contains(r#"unknown field "servers""#));
}

#[test]
fn values_expand_once_and_unset_ones_are_named() {
    let gh = entry(json!({
        "command": "run-${TOOL}",
        "args": ["${secret:a}", "${MISSING:-fallback}"],
        "env": { "KEY": "${TOOL}" },
        "cwd": "sub",
    }));
    let resolved = resolve(
        &gh,
        Path::new("/project"),
        &expansion(&[("TOOL", "gh")], &[("a", "${TOOL}")]),
        "Settings",
    );
    assert_eq!(
        resolved.unwrap(),
        Resolved::Stdio {
            command: "run-gh".into(),
            args: vec!["${TOOL}".into(), "fallback".into()],
            env: vec![("KEY".into(), "gh".into())],
            cwd: "/project/sub".into(),
        }
    );
    let unset = resolve(&gh, Path::new("/p"), &Expansion::default(), "Settings").unwrap_err();
    assert_eq!(
        unset.describe(Audience::Agent),
        "environment variable TOOL is not set in Nerve's environment (referenced in mcp.json); secret a is not set; the user adds it in Settings"
    );
}

#[test]
fn the_digest_covers_the_entry_and_its_scope() {
    let a = entry(json!({ "command": "x", "args": ["1"] }));
    let reordered = entry(json!({ "args": ["1"], "command": "x" }));
    assert_eq!(digest(Scope::User, &a), digest(Scope::User, &reordered));
    assert_ne!(digest(Scope::User, &a), digest(Scope::Project, &a));
    // `printf '{"entry":{"args":["1"],"command":"x"},"scope":"user"}' | sha256sum`
    assert_eq!(
        digest(Scope::User, &a),
        "sha256:5a0b53576b6e78637720e4eec3e3c811391668c8198164b95b8f67fd71f1fb82"
    );
}

#[test]
fn the_review_names_what_leaves_the_machine_and_never_a_value() {
    let http = entry(json!({
        "url": "https://example.com/mcp",
        "headers": { "Authorization": "Bearer ${secret:key}", "X-Org": "${ORG:-none}" },
    }));
    assert_eq!(
        sends_sentences(&grant_snapshot(&http)),
        [
            "Sends secret `key` to `https://example.com/mcp` in header `Authorization`.",
            "Sends environment variable `ORG` to `https://example.com/mcp` in header `X-Org`.",
        ]
    );
    let stdio = entry(json!({ "command": "npx", "env": { "PATH": "${TOKEN}" } }));
    let grants = grant_snapshot(&stdio);
    assert_eq!(
        review_notes(&grants)[1],
        "`PATH` changes what runs or where it looks."
    );
    let redactor = Redactor::new(&stdio, &expansion(&[("TOKEN", "a b\"c")], &[]));
    assert_eq!(
        redactor.redact(r#"a b"c a%20b%22c a b\"c"#),
        "[env:TOKEN] [env:TOKEN] [env:TOKEN]"
    );
}
