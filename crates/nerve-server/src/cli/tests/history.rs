use super::*;

#[test]
fn reasons_hold_no_stored_values() {
    assert_eq!(
        without_content(r#"invalid type: string "a \"secret\"", expected u64"#),
        r#"invalid type: string "…", expected u64"#
    );
    assert_eq!(
        without_content("unknown variant `secret`, expected `a`; missing field `text`"),
        "unknown variant `…`, expected `a`; missing field `text`"
    );
}

/// Raw rows as the released test writes them: the check decodes every JSON column itself.
#[test]
fn every_event_and_tool_row_is_visited_and_failures_are_grouped() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join("data")).unwrap();
    let path = home.path().join("data/nerve.sqlite");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(
        "CREATE TABLE conversation_event (
           id TEXT, conversation_id TEXT, sequence INTEGER, previous_event_id TEXT,
           event_type TEXT, llm_representation TEXT, turn_id TEXT, input_id TEXT,
           payload TEXT, created_at TEXT);
         CREATE TABLE tool_call (
           id TEXT, conversation_id TEXT, turn_id TEXT, provider_call_id TEXT, assistant_event_id TEXT,
           content_index INTEGER, origin TEXT, tool_name TEXT, arguments TEXT, state TEXT,
           supervision TEXT, interaction TEXT, execution_claim TEXT, updated_at TEXT);",
    )
    .unwrap();
    let payload = r#"{"text":"Message","originalText":"Message","source":"user","senderConversationId":null}"#;
    let null_text =
        r#"{"text":null,"originalText":"Message","source":"user","senderConversationId":null}"#;
    let event = |id: &str, sequence: i64, payload: &str| {
        db.execute(
            "INSERT INTO conversation_event VALUES (?1, 'conversation', ?2, NULL, 'user_message', 'user', NULL, NULL, ?3, '2026-10-30T00:00:00.000Z')",
            nerve_storage::db::rusqlite::params![id, sequence, payload],
        )
        .unwrap();
    };
    event("valid", 1, payload);
    for index in 0..5 {
        event(&format!("invalid-{index}"), index + 2, null_text);
    }
    event("invalid-json", 7, "broken JSON");
    let request = format!(
        r#"{{"assetId":"plan","path":"plan.md","targetProfile":{{"name":"coding","digest":"{}"}},"expectedRevision":0,"expectedDigest":"{}"}}"#,
        "a".repeat(64),
        "b".repeat(64)
    );
    let unconfirmed = format!(
        r#"{{"kind":"plan_review","request":{request},"resolution":{{"kind":"plan_review","decision":"approve"}}}}"#
    );
    for (id, interaction) in [
        ("valid-call", None),
        ("missing-confirmation", Some(&unconfirmed)),
    ] {
        db.execute(
            "INSERT INTO tool_call VALUES (?1, 'conversation', 'turn', NULL, NULL, NULL, 'user', 'plan_present', '{}', 'ready', NULL, ?2, NULL, '2026-10-30T00:00:00.000Z')",
            nerve_storage::db::rusqlite::params![id, interaction],
        )
        .unwrap();
    }
    drop(db);

    let report = validate(home.path()).unwrap();
    assert_eq!(
        (
            report.events,
            report.calls,
            report.failed_events,
            report.failed_calls
        ),
        (7, 2, 6, 1)
    );
    let group = |rows: u64, table: &str| {
        report
            .failures
            .iter()
            .find(|failure| failure.rows == rows && failure.reason.starts_with(table))
            .unwrap_or_else(|| panic!("{:?}", report.failures))
    };
    assert_eq!(group(5, "conversation_event").examples.len(), 3);
    assert_eq!(group(1, "conversation_event").examples, ["invalid-json"]);
    assert_eq!(group(1, "tool_call").examples, ["missing-confirmation"]);
    // Checking never changes the home.
    let payload: String = Connection::open(&path)
        .unwrap()
        .query_row(
            "SELECT payload FROM conversation_event WHERE id='invalid-json'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(payload, "broken JSON");
}
