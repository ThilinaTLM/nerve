use serde_json::{Value, json};

use super::*;

fn names(pasted: &Pasted) -> Vec<Option<&str>> {
    pasted.servers.iter().map(|s| s.name.as_deref()).collect()
}

fn read(text: &str) -> Pasted {
    parse(text).expect("readable")
}

#[test]
fn reads_an_mcp_servers_snippet_as_readmes_show_it() {
    let pasted = read(
        &json!({ "mcpServers": { "github": {
            "command": "npx",
            "args": ["-y", "@modelcontextprotocol/server-github"],
            "env": { "GITHUB_TOKEN": "x", "PORT": 80 },
        } } })
        .to_string(),
    );
    assert_eq!(names(&pasted), [Some("github")]);
    assert!(pasted.ignored.is_empty());
    assert_eq!(
        Value::Object(pasted.servers[0].entry.clone()),
        json!({
            "command": "npx",
            "args": ["-y", "@modelcontextprotocol/server-github"],
            "env": { "GITHUB_TOKEN": "x", "PORT": "80" },
        })
    );
}

#[test]
fn reads_one_entry_without_a_name_and_a_url_entry_as_http() {
    let pasted = read(r#"{"url":"https://x.test/mcp"}"#);
    assert_eq!(names(&pasted), [None]);
    assert_eq!(
        Value::Object(pasted.servers[0].entry.clone()),
        json!({ "url": "https://x.test/mcp", "type": "http" })
    );
}

#[test]
fn accepts_a_fragment_without_the_outer_braces() {
    assert_eq!(
        names(&read(r#""pg": { "command": "pg-mcp" }"#)),
        [Some("pg")]
    );
}

#[test]
fn reports_unread_fields_and_keeps_every_server() {
    let pasted =
        read(r#"{"mcpServers":{"a":{"command":"a","oauth":{}},"b":{"url":"https://b.test"}}}"#);
    assert_eq!(pasted.ignored, ["oauth"]);
    assert_eq!(names(&pasted), [Some("a"), Some("b")]);
}

#[test]
fn explains_what_it_cannot_read() {
    assert_eq!(parse("  ").err(), Some("Paste a JSON snippet."));
    assert_eq!(parse("{nope").err(), Some("That is not valid JSON."));
    assert!(parse(r#"{"mcpServers":{}}"#).is_err());
}
