use serde_json::json;

use super::*;

#[test]
fn tail_matches_split_and_tail_semantics() {
    for sample in [
        "",
        "one",
        "one\n",
        "one\ntwo\nthree",
        "one\r\ntwo\r\nthree\r\n",
        "one\n\nthree\n",
    ] {
        for count in [1usize, 2, 6] {
            let lines = split_logical_lines(sample);
            let expected = if lines.len() <= count {
                sample.to_string()
            } else {
                lines[lines.len() - count..].join("\n")
            };
            assert_eq!(
                tail_logical_text(sample, count),
                expected,
                "{sample:?} {count}"
            );
        }
    }
}

#[test]
fn stored_image_results_keep_asset_references() {
    let value = json!({ "contentBlocks": [{ "type": "image", "assetId": "asset_image", "mimeType": "image/png" }] });
    let result = parse_tool_result(&value).unwrap();
    assert!(matches!(
        result.content_blocks.as_deref().unwrap()[0],
        ContentBlock::Image { ref asset_id, .. } if asset_id == "asset_image"
    ));
}

#[test]
fn previews_that_are_not_objects_have_no_result() {
    assert!(parse_tool_result(&json!("plain text")).is_none());
    assert!(parse_tool_result(&Value::Null).is_none());
    // JSON text holding an object parses like the object.
    let parsed = parse_tool_result(&json!(r#"{"content":"x"}"#)).unwrap();
    assert_eq!(parsed.content.as_deref(), Some("x"));
}

#[test]
fn agent_style_results_are_read_through_their_content_blocks() {
    let value = json!({
        "content": [{ "type": "text", "text": "hello" }],
        "details": { "exitCode": 3, "path": "/a" },
    });
    // A content array is not a string, so the direct parse fails and the
    // agent shape applies.
    let parsed = parse_tool_result(&value).unwrap();
    assert_eq!(parsed.content.as_deref(), Some("hello"));
    assert_eq!(parsed.exit_code, Some(3.));
    assert_eq!(parsed.path.as_deref(), Some("/a"));
}

#[test]
fn output_text_falls_back_through_blocks_streams_and_live_output() {
    let blocks = json!({ "contentBlocks": [{ "type": "text", "text": "a" }, { "type": "text", "text": "b" }] });
    let result = parse_tool_result(&blocks);
    assert_eq!(result_output_text(result.as_ref(), &blocks, None), "a\nb");
    let streams = json!({ "stdout": "out\n", "stderr": "err" });
    let result = parse_tool_result(&streams);
    assert_eq!(
        result_output_text(result.as_ref(), &streams, None),
        "out\nerr"
    );
    assert_eq!(result_output_text(None, &Value::Null, Some("live")), "live");
    assert_eq!(result_output_text(None, &Value::Null, None), "");
}

#[test]
fn truncation_is_read_from_details_or_their_truncation_field() {
    assert!(details_truncated(&json!({ "truncated": true })));
    assert!(details_truncated(
        &json!({ "truncation": { "truncated": true } })
    ));
    assert!(!details_truncated(
        &json!({ "truncation": { "truncated": false } })
    ));
}

#[test]
fn output_limits_report_trimmed_output_and_saved_files() {
    let details = json!({ "outputLimits": {
        "model": { "truncated": true, "omittedLines": 40 },
        "live": { "capped": true, "direction": "tail", "maxChars": 10, "maxChunks": 2, "omittedChars": 1200 },
        "artifacts": [{ "kind": "full_output", "path": "/tmp/out.txt" }],
    } });
    let limits = output_limits(&details).unwrap();
    assert!(limits.model_truncated);
    assert_eq!(limits.model_omitted_lines, Some(40.));
    assert!(limits.live_capped);
    assert_eq!(limits.artifacts[0].path, "/tmp/out.txt");
}

#[test]
fn diff_stats_skip_file_headers() {
    assert_eq!(diff_stats(Some("--- a\n+++ b\n-old\n+new\n+more")), (2, 1));
    assert_eq!(diff_stats(None), (0, 0));
}
