use super::*;

#[test]
fn reveal_withholds_incomplete_escapes_even_at_the_source_end() {
    for suffix in ["\\", "\\u", "\\u0", "\\u00", "\\u004"] {
        let text = format!("{{\"content\":\"hi{suffix}");
        assert_eq!(json_text_reveal_boundary(&text, text.len()), 14, "{suffix}");
    }
    let escaped_slash = "{\"content\":\"hi\\\\";
    assert_eq!(
        json_text_reveal_boundary(escaped_slash, escaped_slash.len()),
        escaped_slash.len()
    );
    let complete = "{\"content\":\"hi\\u0041";
    assert_eq!(
        json_text_reveal_boundary(complete, complete.len()),
        complete.len()
    );
}

#[test]
fn reveal_boundaries_keep_characters_and_escaped_backslashes() {
    let text = "{\"content\":\"😀";
    // A cut inside the emoji moves to its end.
    assert_eq!(json_text_reveal_boundary(text, text.len() - 1), text.len());
    let literal = "{\"content\":\"\\\\u12";
    assert_eq!(
        json_text_reveal_boundary(literal, literal.len()),
        literal.len()
    );
}

#[test]
fn handoff_keeps_the_stream_unless_the_final_text_extends_it() {
    let mut handoff = ArgumentHandoff::default();
    assert_eq!(
        handoff.update(Some("{\"content\":\"hel"), None),
        "{\"content\":\"hel"
    );
    let final_args = serde_json::json!({ "content": "hello" });
    assert_eq!(
        handoff.update(None, final_args.as_object()),
        "{\"content\":\"hello\"}"
    );

    // A bounded or differently serialized preview never replaces the stream.
    let mut handoff = ArgumentHandoff::default();
    let text = "{\"path\": \"file\", \"content\": \"long partial";
    handoff.update(Some(text), None);
    let preview = serde_json::json!({ "path": "file", "content": "long…" });
    assert_eq!(handoff.update(None, preview.as_object()), text);
    assert_eq!(
        ArgumentHandoff::default().update(None, final_args.as_object()),
        ""
    );
}

#[test]
fn unknown_tools_preview_partial_json_indented() {
    let preview = draft_args_preview("mystery", None, "{\"a\":1,\"b\":{\"c\":\"x").unwrap();
    assert_eq!(preview, "{\n  \"a\": 1,\n  \"b\": {\n    \"c\": \"x");
    assert!(draft_args_preview("bash", None, "{\"command\":\"ls").is_none());
    assert!(draft_args_preview("mystery", None, "  ").is_none());
}
