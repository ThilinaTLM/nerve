use std::path::PathBuf;

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::*;
use crate::compat_js::HtmlHost;

fn crate_path(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn bundle() -> CompatBundle {
    CompatBundle::load(&crate_path("assets")).unwrap()
}

fn host() -> PolicyHost {
    PolicyHost::start(bundle()).unwrap()
}

fn golden(name: &str) -> Value {
    let path = crate_path("tests/golden").join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn globs_match_as_in_node() {
    let host = host();
    for case in golden("glob.json")["cases"].as_array().unwrap() {
        let (value, pattern) = (case[0].as_str().unwrap(), case[1].as_str().unwrap());
        let result = host.glob(value, pattern, false).ok();
        assert_eq!(result, case[2].as_bool(), "{value:?} {pattern:.80?}");
    }
    // Node ignores case only in the parts of a pattern that have wildcards.
    assert!(host.glob("a.TS", "*.ts", true).unwrap());
    assert!(!host.glob("SRC/a", "src/*", true).unwrap());
}

#[test]
fn shell_commands_parse_as_in_node() {
    let host = host();
    for case in golden("shell.json").as_array().unwrap() {
        let command = case[0].as_str().unwrap();
        let expected: Vec<ShellEntry> = serde_json::from_value(case[1].clone()).unwrap();
        assert_eq!(host.shell_parse(command).unwrap(), expected, "{command}");
    }
}

#[test]
fn arguments_are_checked_like_typebox() {
    let host = host();
    let schema = json!({
        "type": "object",
        "required": ["path"],
        "properties": {
            "path": { "type": "string" },
            "edits": { "type": "array", "minItems": 1 },
        },
    })
    .to_string();
    assert_eq!(host.check_arguments(&schema, r#"{"path":"a"}"#), Ok(None));
    let errors = host
        .check_arguments(&schema, r#"{"edits":[]}"#)
        .unwrap()
        .unwrap();
    assert_eq!(errors[0].required_properties, Some(vec!["path".to_owned()]));
    assert_eq!(errors[1].instance_path.as_deref(), Some("/edits"));
    assert_eq!(
        errors[1].message.as_deref(),
        Some("must not have fewer than 1 items")
    );
}

#[tokio::test]
async fn pages_convert_as_in_node() {
    let host = HtmlHost::new(bundle());
    for case in golden("html.json").as_array().unwrap() {
        let page = case[0].as_str().unwrap().to_owned();
        let markdown = host.convert(page, &CancellationToken::new()).await;
        assert_eq!(markdown.as_deref().ok(), case[1].as_str(), "{}", case[0]);
    }
}

#[tokio::test]
async fn conversion_stops_at_the_time_limit_and_on_cancel() {
    let host = HtmlHost::new(bundle()).with_timeout(std::time::Duration::from_millis(50));
    let page = "<div><p>a <b>b</b></p>".repeat(20_000);
    let error = host.convert(page.clone(), &CancellationToken::new()).await;
    assert_eq!(error.unwrap_err().code, "HTML_CONVERSION_TIMEOUT");
    let cancel = CancellationToken::new();
    cancel.cancel();
    let error = host.convert(page, &cancel).await;
    assert_eq!(error.unwrap_err().code, "HTML_CONVERSION_ABORTED");
}
