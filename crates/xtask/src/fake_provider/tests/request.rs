use super::*;

#[test]
fn the_newest_message_decides_between_user_text_and_tool_result() {
    let body = r#"{"model":"m","messages":[{"role":"system","content":"be brief"},
        {"role":"user","content":[{"type":"text","text":"list files"}]}]}"#;
    let found = facts(Api::Completions, "/v1/chat/completions", body);
    assert_eq!(found.last_user.as_deref(), Some("list files"));
    assert_eq!(found.system, "be brief");

    let body = r#"{"model":"m","system":"s","messages":[{"role":"user","content":"list files"},
        {"role":"user","content":[{"type":"tool_result","tool_use_id":"call_1"}]}]}"#;
    let found = facts(Api::Anthropic, "/v1/messages", body);
    assert_eq!(found.last_user, None);
    assert_eq!(found.tool_result.as_deref(), Some("call_1"));

    let body = r#"{"contents":[{"role":"user","parts":[{"text":"hi"}]}]}"#;
    let found = facts(
        Api::Google,
        "/v1beta/models/g1:streamGenerateContent?alt=sse",
        body,
    );
    assert_eq!(
        (found.model.as_str(), found.last_user.as_deref()),
        ("g1", Some("hi"))
    );
}
