use serde_json::json;

use super::*;

#[test]
fn project_agent_overrides_are_split_by_the_page_that_shows_them() {
    let overrides = json!({
        "reasoningLevel": "high",
        "tools": { "web_search": { "enabled": false } },
        "skills": { "nerve": { "docs": true }, "defaults": { "file": false } },
        "subagents": { "explore": { "enabled": false } },
    });
    assert_eq!(
        agent_override_pointers(&overrides, OverridePage::General),
        ["/reasoningLevel"]
    );
    assert_eq!(
        agent_override_pointers(&overrides, OverridePage::Tools),
        ["/tools/web_search/enabled"]
    );
    assert_eq!(
        agent_override_pointers(&overrides, OverridePage::Skills).len(),
        2
    );
    assert_eq!(
        agent_override_pointers(&overrides, OverridePage::SubAgents),
        ["/subagents/explore/enabled"]
    );
}

#[test]
fn a_model_selection_is_one_setting() {
    let overrides = json!({ "model": { "provider": "openai", "modelId": "gpt" } });
    assert_eq!(
        agent_override_pointers(&overrides, OverridePage::General),
        ["/model"]
    );
}
