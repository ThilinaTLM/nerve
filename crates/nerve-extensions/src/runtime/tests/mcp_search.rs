//! The reference's `mcp-search.test.ts`.

use super::*;

fn tool(server: &str, name: &str, description: &str) -> Value {
    json!({ "server": server, "name": name, "description": description, "inputSchema": {} })
}

fn names(tools: &[Value]) -> Vec<&str> {
    tools.iter().filter_map(|t| t["name"].as_str()).collect()
}

#[test]
fn names_rank_above_titles_and_descriptions_and_every_word_must_match() {
    let mut titled = tool("gh", "open", "Does things.");
    titled["title"] = "Create issue".into();
    let tools = vec![
        tool("gh", "list_repos", "Create an issue list."),
        titled,
        tool("gh", "createIssue", ""),
        tool("gh", "creates_issues", ""),
    ];
    assert_eq!(
        names(&rank(tools.clone(), "create issue")),
        ["createIssue", "creates_issues", "open", "list_repos"]
    );
    assert!(rank(tools.clone(), "create zebra").is_empty());
    assert!(rank(tools, "   ").is_empty());
}

#[test]
fn the_summary_is_the_first_sentence_capped() {
    assert_eq!(summarize(" First  one.\nSecond."), "First one.");
    let long = summarize(&"word ".repeat(100));
    assert_eq!(nerve_compat::utf16::len(&long), 200);
    assert!(long.ends_with('…'));
}

#[test]
fn arguments_render_on_one_line() {
    let schema = json!({
        "type": "object",
        "required": ["owner"],
        "properties": {
            "owner": { "type": "string" },
            "labels": { "type": "array", "items": { "anyOf": [{ "type": "string" }, { "type": "null" }] } },
            "state": { "enum": ["a", "b"] },
            "a b": { "type": ["number", "null"] },
            "nested": { "type": "object", "properties": { "x": { "type": "object", "properties": { "y": { "type": "object", "properties": { "z": {} } } } } } },
        },
    });
    assert_eq!(
        render_arguments(&schema),
        r#"owner: string, labels?: (string | null)[], state?: "a" | "b", "a b"?: number | null, nested?: { x?: { y?: object } }"#
    );
    assert_eq!(render_arguments(&json!({ "type": "object" })), "");
}
