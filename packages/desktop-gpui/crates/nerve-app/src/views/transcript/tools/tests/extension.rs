use serde_json::json;

use super::*;

#[test]
fn the_catalog_keeps_only_extension_tools() {
    let tools = tools_of(&json!({ "tools": [
        { "name": "read" },
        { "name": "web_search", "extension": "web",
          "view": { "header": { "argument": "query" }, "sections": [{ "id": "results", "type": "links" }] } },
        { "name": "jira_get_issue", "extension": "jira" },
    ] }));
    let mut names: Vec<_> = tools.keys().cloned().collect();
    names.sort();
    assert_eq!(names, ["jira_get_issue", "web_search"]);
    assert_eq!(tools["web_search"].sections[0].kind, "links");
    assert_eq!(*tools["jira_get_issue"], ExtensionToolDecl::fallback());
}

#[test]
fn table_cells_render_literally() {
    let table = DisplayTable {
        columns: vec!["name".into(), "note".into()],
        rows: vec![
            vec!["a|b".into(), "*not* emphasis\nsecond line".into()],
            vec!["".into(), "x".into()],
        ],
    };
    assert_eq!(
        table_markdown(&table, 1),
        "| name | note |\n| --- | --- |\n| a\\|b | \\*not\\* emphasis second line |"
    );
    assert!(table_markdown(&table, 2).ends_with("|   | x |"));
}
