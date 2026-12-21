use serde_json::json;

use super::*;

fn tool(name: &str, description: &str, parameters: serde_json::Value) -> PreviewTool {
    PreviewTool {
        name: name.to_string(),
        description: description.to_string(),
        parameters,
    }
}

#[test]
fn renders_tool_definitions_as_markdown() {
    assert_eq!(
        tool_definitions_markdown(&[]),
        "No tools are available for the next request."
    );
    let text = tool_definitions_markdown(&[tool(
        "bash",
        "  Run a command.  ",
        json!({ "type": "object", "properties": { "command": { "type": "string" } } }),
    )]);
    assert!(text.starts_with("# bash\n\nRun a command.\n\n```json\n"));
    assert!(text.contains("\"command\""));
    assert!(text.ends_with("```\n"));
}

#[test]
fn keeps_the_preview_and_tool_count_from_the_result() {
    let tab = request_preview_tab(
        "conv_1".into(),
        "proj_1".into(),
        PreviewSection::Tools,
        &json!({
            "status": "available",
            "systemPrompt": "You are helpful.",
            "tools": [{
                "name": "bash",
                "description": "Run a command.",
                "parameters": { "type": "object" }
            }],
            "resolution": {}
        }),
    );
    assert_eq!(tab.source_id, "conv_1");
    assert_eq!(tab.section, PreviewSection::Tools);
    assert_eq!(tab.system_prompt, "You are helpful.");
    assert_eq!(tab.tool_count, Some(1));
    assert_eq!(tab.tools_label(), "Tools (1)");
    assert!(tab.tools_text.as_deref().unwrap().contains("# bash"));
    assert_eq!(tab.text(), tab.tools_text.as_deref().unwrap());
}

#[test]
fn an_unavailable_preview_explains_itself_in_both_sections() {
    let mut tab = request_preview_tab(
        "conv_1".into(),
        "proj_1".into(),
        PreviewSection::SystemPrompt,
        &json!({ "status": "unavailable", "diagnostics": [] }),
    );
    assert_eq!(tab.system_prompt, UNAVAILABLE_TEXT);
    assert_eq!(tab.tool_count, None);
    assert_eq!(tab.tools_label(), "Tools");
    assert_eq!(tab.text(), UNAVAILABLE_TEXT);
    tab.section = PreviewSection::Tools;
    assert_eq!(tab.text(), UNAVAILABLE_TEXT);
    assert_eq!(tab.id(), "preview:conv_1");
}
