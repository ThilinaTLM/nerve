use serde_json::json;

use super::super::tests::{call, parse};
use super::*;

fn summarize_row(row: &ToolRow) -> Summary {
    let view = parse(row);
    summarize(&view, row, &ArgPresentation::default())
}

#[test]
fn grep_chips_use_the_authoritative_totals() {
    let row = call(
        "grep",
        json!({ "pattern": "x" }),
        json!({ "matches": [{ "path": "a", "line": 1, "text": "hit" }], "details": { "totalMatches": 1, "totalFiles": 1 } }),
    );
    let texts: Vec<String> = summarize_row(&row)
        .meta
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert_eq!(texts, ["1 match", "1 file"]);
}

#[test]
fn bash_details_count_hidden_command_lines_and_output() {
    let command = (0..10)
        .map(|i| format!("echo {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let output = (0..20)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let row = call(
        "bash",
        json!({ "command": command }),
        json!({ "content": output, "exitCode": 0 }),
    );
    let summary = summarize_row(&row);
    // 4 hidden command lines + 14 hidden output lines.
    assert_eq!(summary.details.unwrap().hidden, 18);
    assert_eq!(summary.primary.unwrap().text, "inline");
    let texts: Vec<String> = summary.meta.into_iter().map(|c| c.text).collect();
    assert_eq!(texts, ["exit 0", "20 lines"]);
}

#[test]
fn web_fetch_chips_name_status_type_and_size() {
    let row = call(
        "web_fetch",
        json!({ "url": "https://a.test" }),
        json!({ "content": "hi", "details": { "url": "https://a.test", "status": 404, "contentType": "text/html", "size": 2048, "converted": true } }),
    );
    let chips = summarize_row(&row).meta;
    let texts: Vec<&str> = chips.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(texts, ["404", "text/html", "2.0 KB", "markdown"]);
    assert_eq!(chips[0].tone, Tone::Destructive);
}

#[test]
fn output_limits_add_trimmed_and_full_output_chips() {
    let row = call(
        "bash",
        json!({ "command": "x" }),
        json!({ "content": "a", "exitCode": 0, "details": { "outputLimits": {
            "model": { "truncated": true, "omittedLines": 1200 },
            "artifacts": [{ "kind": "full_output", "path": "/tmp/full.txt" }] } } }),
    );
    let chips = summarize_row(&row).meta;
    let texts: Vec<&str> = chips.iter().map(|c| c.text.as_str()).collect();
    assert!(texts.contains(&"LLM trimmed · 1,200 lines"));
    assert!(texts.contains(&"full output"));
}
