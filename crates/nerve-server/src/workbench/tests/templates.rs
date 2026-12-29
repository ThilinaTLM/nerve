use super::*;

fn template(name: &str, source: &str, state: &str) -> PromptTemplate {
    serde_json::from_value(json!({
        "name": name, "text": "t", "source": source, "state": state, "overridden": false,
    }))
    .expect("a template")
}

#[test]
fn each_scope_lists_its_own_templates_and_broken_files() {
    let listed = PromptTemplateListResult {
        templates: vec![
            template("ours", "project", "needs_review"),
            template("mine", "user", "active"),
            template("pr", "builtin", "active"),
        ],
        diagnostics: serde_json::from_value(json!([
            { "path": "/home/me/agent/templates/Bad.md", "level": "error", "code": "x", "message": "m" },
            { "path": "/work/.nerve/templates/empty.md", "level": "error", "code": "x", "message": "m" },
        ]))
        .expect("diagnostics"),
    };
    let ids = |found: &[Value]| -> Vec<String> {
        let id = |entry: &Value| entry["id"].as_str().unwrap_or_default().to_owned();
        found.iter().map(id).collect()
    };
    let home = Path::new("/home/me/agent/templates");
    let project = resources(true, home, &listed);
    assert_eq!(ids(&project), ["ours", "empty"]);
    assert_eq!(project[0]["approval"]["where"], APPROVAL_PLACE);
    assert_eq!(project[1]["state"], "invalid");
    assert_eq!(ids(&resources(false, home, &listed)), ["mine", "pr", "Bad"]);
}
