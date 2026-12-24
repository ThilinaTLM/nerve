use super::*;

#[test]
fn every_format_marks_the_first_delta_for_gates_and_ends_cleanly() {
    let reply: Reply = serde_json::from_value(serde_json::json!({
        "text": ["a", "b"],
        "toolCalls": [{ "id": "call_1", "name": "ls", "args": {} }],
    }))
    .expect("reply");
    for api in [
        Api::Completions,
        Api::Responses,
        Api::Anthropic,
        Api::Google,
    ] {
        let stream = encode(api, "m", &reply);
        let head = stream.events[..stream.first_delta].concat();
        assert!(head.contains("\"a\""), "{api:?}: {head}");
        assert!(!head.contains("\"b\""), "{api:?}: {head}");
        assert!(stream.events.concat().contains("call_1"), "{api:?}");
    }
}
